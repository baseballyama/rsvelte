use std::borrow::Cow;

use oxc_ast::ast::{
    BindingIdentifier, ChainElement, Expression, IdentifierName, IdentifierReference, Statement,
};
use oxc_ast_visit::Visit;
use oxc_semantic::{ScopeId, SymbolId};
use oxc_span::{SPAN, Span};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerSyntaxTree, NodeKind,
};
use rsvelte_svelte_semantic::resolve::{BindingKind, Resolution, TemplateScope};
use rsvelte_typescript_tree::ExpressionIdentifier;
use rustc_hash::FxHashSet;

use super::ClientCompilationContext;
use crate::lower::builder::Runtime;
use crate::lower::script::{Bound, Exempt, Held, Read, ScriptRewrite};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `validate_binding`: a development build checks that a binding to a member writes
    /// to something reactive.
    pub(super) fn validate_binding(&self, attribute: &Attribute) -> Option<Statement<'o>> {
        let AttributeValue::Bind(expression) = attribute.value else {
            return None;
        };
        if !self.development.dev
            || self
                .tracker
                .ignored(attribute.span, "binding_property_non_reactive")
        {
            return None;
        }
        let source = self
            .javascript
            .get_expression(expression)
            .get_inner_expression();
        let member = source.as_member_expression()?;
        // Upstream reads `$store.key` without validating it.
        let mut root = member.object();
        while let Some(inner) = root.get_inner_expression().as_member_expression() {
            root = inner.object();
        }
        if let Expression::Identifier(name) = root.get_inner_expression()
            && name.name.starts_with('$')
            && self
                .stores
                .iter()
                .any(|store| store.as_str() == name.name.as_str())
        {
            return None;
        }
        let b = self.b;
        let mut object = self.rewrite(member.object());
        if self.in_store_each {
            object = b.sequence([b.runtime("mark_store_binding", []), object]);
        }
        let property = match member {
            oxc_ast::ast::MemberExpression::ComputedMemberExpression(computed) => {
                self.rewrite(&computed.expression)
            }
            oxc_ast::ast::MemberExpression::StaticMemberExpression(member) => {
                b.string(&member.property.name)
            }
            oxc_ast::ast::MemberExpression::PrivateFieldExpression(private) => {
                b.string(&private.field.name)
            }
        };
        let (line, column) = self.locate(attribute.span.start_offset);
        let call = b.runtime(
            "validate_binding",
            [
                b.string(attribute.span.text(self.source_text)),
                self.waits.array(b, &self.suspension(expression).blockers),
                b.thunk(object),
                b.thunk(property),
                b.number(f64::from(line)),
                b.number(f64::from(column)),
            ],
        );
        Some(b.statement(call))
    }

    pub(super) fn binding_accessors(
        &self,
        expression: ExpressionIdentifier,
        held: Held<'_>,
    ) -> (Expression<'o>, Expression<'o>) {
        if let Expression::SequenceExpression(s) = self
            .javascript
            .get_expression(expression)
            .get_inner_expression()
            && let [get, set] = s.expressions.as_slice()
        {
            return (
                self.callback(get, Exempt::BINDING),
                self.callback(set, Exempt::BINDING),
            );
        }
        let b = self.b;
        let value = self.expression(expression);
        // A development build names the accessors, so that `$inspect` traces read well.
        let get = if self.development.dev {
            b.function_expression(
                Some("get"),
                b.parameters([]),
                [b.return_(Some(value))],
                false,
            )
        } else {
            b.thunk(value)
        };
        let set = self.binding_setter(expression, held);
        (get, set)
    }

    /// Upstream `build_bind_this`: `$.bind_this(node, set, get, values)`. The `{#each}` names the
    /// target reads are passed to both accessors, so that a torn down item clears its own entry.
    /// A regular element is the only value written unproxied.
    pub(super) fn bind_this(
        &self,
        expression: ExpressionIdentifier,
        node: Expression<'o>,
        element: bool,
        exempt: Exempt,
        bound: Bound,
    ) -> Expression<'o> {
        let b = self.b;
        let source = self
            .javascript
            .get_expression(expression)
            .get_inner_expression();
        let (getter, setter) = match source {
            Expression::SequenceExpression(s) if let [get, set] = s.expressions.as_slice() => {
                (get, Some(set))
            }
            _ => (source, None),
        };
        let names = each_names(
            self.res,
            self.custom_element.is_some(),
            &self.each_scopes,
            getter,
        );
        let reads = if names.is_empty() {
            Cow::Borrowed(&self.reads)
        } else {
            let mut reads = self.reads.clone();
            for &(symbol, ..) in &names {
                reads.insert(symbol, Read::Plain);
            }
            Cow::Owned(reads)
        };
        let read = self.rewriter();
        // Upstream passes each name as the target first reads it.
        let values: Vec<_> = (names.iter())
            .map(|&(symbol, name, span)| {
                read.read_symbol(symbol, name, span)
                    .unwrap_or_else(|| b.id_at(name, span))
            })
            .collect();
        let ids = names
            .iter()
            .map(|&(_, name, span)| b.parameter(b.binding_at(name, span)));
        let mut rewrite = ScriptRewrite {
            template: Some(&*reads),
            ..self.rewriter()
        };
        // Upstream visits the getter and the setter as the directive's own children.
        let get = rewrite.callbacks(getter, exempt);
        let held = if element { Held::Given } else { Held::Proxied };
        let set = match setter {
            Some(set) => rewrite.callbacks(set, exempt),
            None => rewrite.binding_assignment(source, held, bound),
        };
        let parameter = |name| b.parameter(b.binding(name));
        let get = match get {
            // Upstream builds a new arrow around the body, which maps nowhere.
            Expression::ArrowFunctionExpression(mut f) => {
                f.span = SPAN;
                f.params = b.formal_parameters(ids.clone());
                Expression::ArrowFunctionExpression(f)
            }
            get if setter.is_some() => get,
            get => b.arrow(b.formal_parameters(ids.clone()), optional_chain(b, get)),
        };
        let set = match set {
            Expression::ArrowFunctionExpression(mut f) => {
                let first = if f.params.items.is_empty() {
                    parameter("_")
                } else {
                    f.params.items.remove(0)
                };
                f.span = SPAN;
                f.params = b.formal_parameters(std::iter::once(first).chain(ids));
                Expression::ArrowFunctionExpression(f)
            }
            set if setter.is_some() => set,
            set => b.arrow(
                b.formal_parameters(std::iter::once(parameter("$$value")).chain(ids)),
                set,
            ),
        };
        let values = (!values.is_empty()).then(|| b.thunk(b.array(values)));
        b.runtime_some("bind_this", vec![Some(node), Some(set), Some(get), values])
    }

    pub(super) fn binding_setter(
        &self,
        expression: ExpressionIdentifier,
        held: Held<'_>,
    ) -> Expression<'o> {
        if let Expression::SequenceExpression(s) = self
            .javascript
            .get_expression(expression)
            .get_inner_expression()
            && let [_, set] = s.expressions.as_slice()
        {
            return self.callback(set, Exempt::BINDING);
        }
        let b = self.b;
        let assignment = self.binding_assignment(expression, held, Bound::Directive);
        if self.development.dev {
            let body = [b.statement(assignment)];
            return b.function_expression(Some("set"), b.parameters(["$$value"]), body, false);
        }
        crate::lower::builder::unthunk(b.arrow(b.parameters(["$$value"]), assignment))
    }

    /// `expression = $$value`, as the script rewrites an assignment to it.
    pub(super) fn binding_assignment(
        &self,
        expression: ExpressionIdentifier,
        held: Held<'_>,
        bound: Bound,
    ) -> Expression<'o> {
        let source = self
            .javascript
            .get_expression(expression)
            .get_inner_expression();
        self.rewriter().binding_assignment(source, held, bound)
    }
}

/// Upstream's scope of each `{#each}`, which holds its context, its index and the `{@const}`s
/// of its body; this tree opens a scope for the context and another for the body.
pub(super) fn each_scopes(tree: &CompilerSyntaxTree, res: &Resolution) -> FxHashSet<ScopeId> {
    let mut scopes = FxHashSet::default();
    for (identifier, node) in tree.nodes.iter_enumerated() {
        if let NodeKind::Each(each) = &node.kind {
            let opened = [
                TemplateScope::Each(identifier),
                TemplateScope::Fragment(each.body),
            ];
            scopes.extend(
                opened
                    .into_iter()
                    .filter_map(|scope| res.template_scope(scope)),
            );
        }
    }
    scopes
}

/// The names a `bind:this` target reads that an `{#each}`'s scope declares, in order, except a
/// signal, which the accessors read themselves. Upstream skips a name it has met before as
/// anything, even a property key.
fn each_names<'e>(
    res: &Resolution,
    accessors: bool,
    each_scopes: &FxHashSet<ScopeId>,
    e: &Expression<'e>,
) -> Vec<(SymbolId, &'e str, Span)> {
    struct Names<'r, 'e> {
        res: &'r Resolution,
        accessors: bool,
        each_scopes: &'r FxHashSet<ScopeId>,
        seen: FxHashSet<&'e str>,
        found: Vec<(SymbolId, &'e str, Span)>,
    }
    impl<'e> Names<'_, 'e> {
        fn first(&mut self, name: &'e str) -> bool {
            self.seen.insert(name)
        }
    }
    impl<'e> Visit<'e> for Names<'_, 'e> {
        fn visit_identifier_reference(&mut self, it: &IdentifierReference<'e>) {
            let name = it.name.as_str();
            if self.first(name)
                && let Some(symbol) = self.res.symbol(it)
                && self
                    .each_scopes
                    .contains(&self.res.scoping().symbol_scope_id(symbol))
                && !self.res.is_state_source(symbol, self.accessors)
                && !matches!(
                    self.res.binding(symbol).kind,
                    BindingKind::Derived | BindingKind::DerivedBy
                )
            {
                self.found.push((symbol, name, it.span));
            }
        }

        fn visit_identifier_name(&mut self, it: &IdentifierName<'e>) {
            self.first(it.name.as_str());
        }

        fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'e>) {
            self.first(it.name.as_str());
        }
    }
    let mut names = Names {
        res,
        accessors,
        each_scopes,
        seen: FxHashSet::default(),
        found: Vec::new(),
    };
    names.visit_expression(e);
    names.found
}

/// Upstream makes every member of a `bind:this` getter optional, as the object may be gone.
fn optional_chain<'o>(b: &crate::lower::Builder<'o>, mut get: Expression<'o>) -> Expression<'o> {
    let mut link = &mut get;
    loop {
        match link {
            Expression::StaticMemberExpression(m) => {
                m.optional = true;
                link = &mut m.object;
            }
            Expression::ComputedMemberExpression(m) => {
                m.optional = true;
                link = &mut m.object;
            }
            _ => break,
        }
    }
    let element = match get {
        Expression::StaticMemberExpression(m) => ChainElement::StaticMemberExpression(m),
        Expression::ComputedMemberExpression(m) => ChainElement::ComputedMemberExpression(m),
        get => return get,
    };
    Expression::new_chain_expression(SPAN, element, b)
}
