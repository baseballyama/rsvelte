use oxc_ast::ast::{
    Expression, LogicalOperator, ObjectMethodKind, ObjectPropertyKind, PropertyKey, Statement,
};
use oxc_span::{GetSpanMut, SPAN, Span};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier, Element, Modifiers, NodeKind, Part,
};
use rsvelte_svelte_semantic::evaluate::Evaluator;

use super::{ClientCompilationContext, Frag, Lists, Memo, NodeVar, R};
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::component::{
    Callee, DefaultSlot, Entry, Prop, bind_this, callee, child_snippets, keyed_at, props,
    props_expression, push_accessors, push_binding, push_children,
};
use crate::lower::derived::{Created, callback};
use crate::render_plan::slot_name;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `build_component`; a `standalone` component is its fragment's only node, so it
    /// has no comment in the template to mount at.
    pub(super) fn component(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        standalone: bool,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("a component element")
        };
        let callee = callee(tree, self.javascript, self.res, identifier);
        // Upstream renders `<svelte:component>` through `$$component`, a name it never generates.
        let intermediate = match callee {
            Callee::Dynamic(_) => Some(self.names.generate(element.name.text(self.source_text))),
            Callee::This(_) => Some("$$component".to_owned()),
            Callee::Static(_) | Callee::OwnFunction => None,
        };
        let mut lets = self.let_directives(identifier, element)?;
        let fills_slot = slot_name(tree, self.source_text, element.attributes).is_some();
        let mut memo = Memo::derived();
        let mut parts = Vec::new();
        let mut accessors = Vec::new();
        let mut custom_properties = Vec::new();
        for prop in props(
            tree.attributes(element.attributes),
            self.source_text,
            self.javascript,
        ) {
            self.push_prop(
                prop,
                &mut memo,
                &mut parts,
                &mut accessors,
                &mut custom_properties,
            );
        }
        self.push_events(
            tree.attributes(element.attributes),
            &mut parts,
            &mut accessors,
        );
        let (mut statements, snippets) =
            child_snippets(tree, self.javascript, element.children, |snippet| {
                self.snippet_declaration(snippet)
            })?;
        let default = DefaultSlot::of(
            tree,
            self.javascript,
            self.source_text,
            element,
            Target::Client,
        );
        let plan = self.plan;
        let callbacks = plan
            .slots(identifier, element.children)
            .map(|(name, region)| {
                let mut body = self.region_without(region, is_snippet)?;
                if name == "default" && !fills_slot && !body.is_empty() {
                    body.splice(0..0, std::mem::take(&mut lets));
                }
                Ok((name, b.parameters(["$$anchor", "$$slotProps"]), body))
            });
        push_children(b, &mut parts, &snippets, callbacks, default)?;
        let props = props_expression(b, parts, Target::Client);
        statements.extend(self.memo_deriveds(memo));
        // Upstream mounts a component with CSS custom properties in an element that holds them.
        let anchor = if custom_properties.is_empty() {
            node.id(b)
        } else {
            b.member(node.id(b), "lastChild")
        };
        let call = b.statement(self.instantiate(element, callee, intermediate, anchor, props));
        match self.mount(identifier, node, custom_properties, standalone, frag) {
            None => statements.push(call),
            Some((set, reset)) => statements.extend([set, call, reset]),
        }
        lists.initializer.append(&mut accessors);
        // Upstream declares a slot filler's own directives before it, where its attributes see
        // them.
        if fills_slot {
            lists.initializer.append(&mut lets);
        }
        lists.initializer.push(if statements.len() == 1 {
            statements.pop().expect("one statement")
        } else {
            b.block(statements)
        });
        Ok(())
    }

    /// Mounts the component at `node`, or in an element around it that holds its CSS custom
    /// properties, then the statements that set and reset them around the call.
    fn mount(
        &self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        custom_properties: Vec<ObjectPropertyKind<'o>>,
        standalone: bool,
        frag: &mut Frag<'o>,
    ) -> Option<(Statement<'o>, Statement<'o>)> {
        let b = self.b;
        if custom_properties.is_empty() {
            if !standalone {
                frag.tpl.push_comment();
            }
            None
        } else {
            let svg = self.plan.namespace(identifier) == crate::render_plan::Namespace::Svg;
            frag.tpl
                .push_element(if svg { "g" } else { "svelte-css-wrapper" }, false);
            if !svg {
                frag.tpl
                    .set_prop("style", Some("display: contents".to_owned()));
            }
            frag.tpl.push_comment();
            frag.tpl.pop_element();
            let properties = b.thunk(b.object(custom_properties));
            Some((
                b.statement(b.runtime("css_props", [node.id(b), properties])),
                b.statement(b.runtime("reset", [node.id(b)])),
            ))
        }
    }

    /// The call that renders the component at `anchor`, through `$.component` when it may change.
    fn instantiate(
        &self,
        element: &Element,
        callee: Callee,
        intermediate: Option<String>,
        anchor: Expression<'o>,
        props: Expression<'o>,
    ) -> Expression<'o> {
        let b = self.b;
        let this = bind_this(
            self.compiler_syntax_tree.attributes(element.attributes),
            self.source_text,
        );
        let instance = |call| match this {
            Some(target) => self.bind_this(target, call, false),
            None => call,
        };
        // Upstream lines the call up with the tag's name, which `<svelte:component>` lacks.
        let location = match callee {
            Callee::This(_) => SPAN,
            _ => Span::new(element.name.start_offset, element.name.end_offset),
        };
        match (intermediate, callee.read(|e| self.expression(e))) {
            (Some(intermediate), Some(read)) => {
                let inner = b.call(b.id_at(&intermediate, location), [b.id("$$anchor"), props]);
                let inner = b.statement(instance(inner));
                let render =
                    b.arrow_block(b.parameters(["$$anchor", &intermediate]), [inner], false);
                b.runtime("component", [anchor, b.thunk(read), render])
            }
            (_, read) => {
                let mut function = read.unwrap_or_else(|| b.id(&self.component_name));
                *function.span_mut() = location;
                instance(b.call(function, [anchor, props]))
            }
        }
    }

    /// Upstream's `$$events`: each `on:` handler by event name, in the order the names first
    /// appear, an array where a name has several.
    fn push_events(
        &mut self,
        attributes: &[Attribute],
        parts: &mut Vec<Entry<'o>>,
        declarations: &mut Vec<Statement<'o>>,
    ) {
        let b = self.b;
        let mut events: Vec<(&str, Vec<Expression<'o>>)> = Vec::new();
        for attribute in attributes {
            let AttributeValue::On { handler, modifiers } = attribute.value else {
                continue;
            };
            let mut lists = Lists::default();
            let mut handler = self.directive_handler(handler, &mut lists);
            declarations.append(&mut lists.initializer);
            if modifiers.contains(Modifiers::ONCE) {
                handler = b.runtime("once", [handler]);
            }
            let name = attribute.name.text(self.source_text);
            match events.iter_mut().find(|(n, _)| *n == name) {
                Some((_, handlers)) => handlers.push(handler),
                None => events.push((name, vec![handler])),
            }
        }
        if events.is_empty() {
            return;
        }
        let properties = events.into_iter().map(|(name, mut handlers)| {
            let value = if handlers.len() == 1 {
                handlers.pop().expect("one handler")
            } else {
                b.array(handlers)
            };
            b.init(name, value)
        });
        parts.push(Entry::Property(b.init("$$events", b.object(properties))));
    }

    /// Upstream `Memoizer.deriveds`: `let $0 = $.derived(() => value)` for each memoized value.
    pub(super) fn memo_deriveds(&self, memo: Memo<'o>) -> impl Iterator<Item = Statement<'o>> {
        let b = self.b;
        memo.entries.into_iter().map(move |m| {
            let source =
                (m.source).map(|s| self.javascript.get_expression(s).get_inner_expression());
            let thunk = callback(b, self.res, source, m.value, Created::Template);
            b.let_(&m.name, Some(b.runtime("derived", [thunk])))
        })
    }

    /// A prop as a property or a spread; memoized values become deriveds in `memo`.
    fn push_prop(
        &self,
        prop: Prop<'_>,
        memo: &mut Memo<'o>,
        parts: &mut Vec<Entry<'o>>,
        accessors: &mut Vec<Statement<'o>>,
        custom_properties: &mut Vec<ObjectPropertyKind<'o>>,
    ) {
        let b = self.b;
        match prop {
            Prop::CustomProperty(a) => {
                let (value, _) = self.attribute_value(a, memo, false);
                custom_properties.push(b.init(a.name.text(self.source_text), value));
            }
            Prop::Accessors(a, get, set) => {
                let functions = (self.rewrite(get), self.rewrite(set));
                let name = a.name.text(self.source_text);
                push_accessors(b, parts, accessors, name, functions, &self.names);
            }
            Prop::Value(a) => {
                let if_state = self.wraps_in_derived(&a.value);
                let (value, has_state) = self.attribute_value(a, memo, if_state);
                let name = a.name.text(self.source_text);
                parts.push(Entry::Property(if has_state {
                    b.getter(name, value)
                } else {
                    b.init(name, value)
                }));
            }
            Prop::Attach(e) => {
                let mut value = self.expression(e);
                // Upstream reads a stateful attachment when the component attaches it.
                if self.an.meta(e).has_state {
                    let javascript = self.javascript.get_expression(e);
                    let evaluation = Evaluator::new(self.res).evaluate(javascript);
                    let callee = if evaluation.is_function {
                        value
                    } else {
                        b.logical(value, LogicalOperator::Or, b.member(b.id("$"), "noop"))
                    };
                    let call = b.call(callee, [b.id("$$node")]);
                    value = b.arrow(b.parameters(["$$node"]), call);
                }
                let key = PropertyKey::from(b.runtime("attachment", []));
                parts.push(Entry::Property(b.property(key, value)));
            }
            Prop::Spread(e) => {
                let built = self.expression(e);
                let value = self.memoize(memo, e, built, false);
                parts.push(Entry::Spread(if self.an.meta(e).has_state {
                    b.thunk(value)
                } else {
                    value
                }));
            }
            Prop::Bind(a, target) => {
                let value = self.expression(target);
                let setter = vec![b.statement(self.binding_assignment(target, false))];
                let name = a.name.text(self.source_text);
                // A store read through a binding tells the store it is bound.
                let store = matches!(
                    self.javascript.get_expression(target).get_inner_expression(),
                    Expression::Identifier(identifier) if self.rewriter().is_store(identifier)
                );
                // Upstream maps the accessors' keys to the whole `bind:name`.
                let key = Span::new(a.span.start_offset, a.name.span().end_offset);
                if store {
                    let mark = b.statement(b.runtime("mark_store_binding", []));
                    let get = vec![mark, b.return_(Some(value))];
                    let getter = b.accessor(ObjectMethodKind::Get, name, b.parameters([]), get);
                    let setter = b.accessor(
                        ObjectMethodKind::Set,
                        name,
                        b.parameters(["$$value"]),
                        setter,
                    );
                    parts.push(Entry::Property(keyed_at(getter, key)));
                    parts.push(Entry::Property(keyed_at(setter, key)));
                } else {
                    push_binding(b, parts, (name, key), value, setter);
                }
            }
        }
    }

    /// So that the child does not rerun a stateful value on each read; upstream skips names and
    /// members, but not an optional chain, which is a `ChainExpression`.
    fn wraps_in_derived(&self, value: &AttributeValue) -> bool {
        let simple = |e| {
            matches!(
                self.javascript.get_expression(e).get_inner_expression(),
                Expression::Identifier(_)
                    | Expression::StaticMemberExpression(_)
                    | Expression::ComputedMemberExpression(_)
                    | Expression::PrivateFieldExpression(_)
            )
        };
        match value {
            &AttributeValue::Expression { expression, .. } => !simple(expression),
            AttributeValue::Interpolated(parts) => parts.iter().any(
                |part| matches!(*part, Part::Expression { expression, .. } if !simple(expression)),
            ),
            _ => false,
        }
    }
}

/// The hoisted children a component declares itself.
const fn is_snippet(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::Snippet(_))
}
