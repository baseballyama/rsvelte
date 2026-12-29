use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{BindingPattern, Expression, PropertyKey};
use oxc_ast_visit::VisitMut;
use oxc_span::{SPAN, Span};
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};
use rsvelte_typescript_tree::DeclarationIdentifier;

use super::{ClientCompilationContext, Lists};
use crate::input::Target;
use crate::lower::async_arrow::{Body, async_arrow};
use crate::lower::builder::Runtime;
use crate::lower::paths::bound_names;
use crate::lower::script::{self, Read};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `DeclarationTag` (client): declared with the fragment's `{@const}`s.
    pub(super) fn declaration_tag(
        &self,
        identifier: CompilerNodeIdentifier,
        declaration: DeclarationIdentifier,
        l: &mut Lists<'o>,
    ) {
        let declaration = self.javascript.get_declaration(declaration);
        let rewriter = &mut self.rewriter();
        let Some(scheduled) = self.waits.scheduled(identifier) else {
            let lowered = script::lower_declaration_tag(rewriter, declaration, &self.names);
            l.consts.extend(lowered);
            return;
        };
        let step = script::declaration_step(rewriter, declaration, &self.names);
        l.consts.extend(step.declared);
        l.steps
            .push(self.b, &self.waits, Target::Client, scheduled, step.run);
    }

    /// Upstream `ConstTag` (client): `const x = $.derived(() => init)`, read through `$.get`. A
    /// destructured tag keeps its names in one derived object, `computed_const`.
    pub(super) fn const_tag(&mut self, identifier: CompilerNodeIdentifier, l: &mut Lists<'o>) {
        let b = self.b;
        let NodeKind::Const { declaration } = self.compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!("a const tag")
        };
        let d = &self.javascript.get_declaration(declaration).declarations[0];
        let init = d.init.as_ref().expect("a `{@const}` has an initializer");
        if let BindingPattern::BindingIdentifier(id) = &d.id {
            let value = self.rewrite(init.get_inner_expression());
            self.declare_const(
                identifier,
                (&id.name, id.span),
                &id.name,
                Body::Expression(value),
                l,
            );
            self.reads.insert(id.symbol_id(), Read::Get);
            return;
        }
        let mut names = Vec::new();
        bound_names(&d.id, false, &mut |binding, _| names.push(binding));
        // Inside the derived the names are plain variables.
        for binding in &names {
            self.reads.insert(binding.symbol_id(), Read::Plain);
        }
        let value = self.rewrite(init.get_inner_expression());
        let body = if is_simple_object_pattern(&d.id) {
            vec![b.return_(Some(value))]
        } else {
            let mut pattern = d.id.clone_in_with_semantic_ids(b.allocator());
            self.rewriter().visit_binding_pattern(&mut pattern);
            let object = b.object(
                names
                    .iter()
                    .map(|n| b.init(&n.name, b.id_at(&n.name, n.span))),
            );
            vec![
                b.declaration(
                    oxc_ast::ast::VariableDeclarationKind::Const,
                    [b.declarator(pattern, Some(value))],
                ),
                b.return_(Some(object)),
            ]
        };
        let object = self.names.generate("computed_const");
        self.declare_const(
            identifier,
            (&object, SPAN),
            "[@const]",
            Body::Block(body),
            l,
        );
        for binding in names {
            self.reads
                .insert(binding.symbol_id(), Read::Field(object.as_str().into()));
        }
    }
}

impl<'o> ClientCompilationContext<'_, 'o> {
    /// `const name = $.derived(() => value)`, which a development build names `label` and computes
    /// at once, so that it fails where it is declared. One that waits is assigned in a step.
    fn declare_const(
        &self,
        identifier: CompilerNodeIdentifier,
        (name, span): (&str, Span),
        label: &str,
        value: Body<'o>,
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        let dev = self.development.dev;
        let label = dev.then(|| b.string(label));
        let awaits = value.awaits();
        let derived = if awaits {
            let value = async_arrow(b, b.parameters([]), value);
            let derived = b.runtime_some("async_derived", vec![Some(value), label]);
            Expression::new_await_expression(SPAN, derived, b)
        } else {
            let derived = match value {
                Body::Expression(value) => b.thunk(value),
                Body::Block(body) => b.arrow_block(b.parameters([]), body, false),
            };
            let derived = b.runtime("derived", [derived]);
            match label {
                Some(label) => b.runtime("tag", [derived, label]),
                None => derived,
            }
        };
        if let Some(scheduled) = self.waits.scheduled(identifier) {
            l.consts.push(b.let_(name, None));
            let assignment = b.statement(b.assign_name(name, derived));
            let step = script::step(b, vec![assignment], awaits);
            l.steps
                .push(b, &self.waits, Target::Client, scheduled, step);
            return;
        }
        l.consts.push(b.const_at(name, span, derived));
        if dev {
            l.consts.push(b.statement(b.runtime("get", [b.id(name)])));
        }
    }
}

/// `{ a, b }`, whose object the derived can return as it is.
fn is_simple_object_pattern(pattern: &BindingPattern<'_>) -> bool {
    let BindingPattern::ObjectPattern(object) = pattern else {
        return false;
    };
    object.rest.is_none()
        && object.properties.iter().all(|p| {
            matches!((&p.key, &p.value), (PropertyKey::StaticIdentifier(key), BindingPattern::BindingIdentifier(value)) if key.name == value.name)
        })
}
