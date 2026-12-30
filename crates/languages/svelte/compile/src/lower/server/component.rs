use oxc_allocator::ArenaBox;
use oxc_ast::ast::{
    BindingPattern, BindingProperty, Expression, FormalParameters, ObjectPropertyKind, Statement,
};
use oxc_span::SPAN;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, Element, NodeKind};

use super::promises::{Child, Promises};
use super::template::Template;
use super::{
    BLOCK_CLOSE, BLOCK_OPEN, BLOCK_OPEN_ELSE, EMPTY_COMMENT, R, ServerCompilationContext,
    set_settled,
};
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::component::{
    DefaultSlot, Entry, Prop, SlotCallback, callee, child_snippets, component_blockers, props,
    props_expression, push_accessors, push_binding, push_children,
};
use crate::lower::lets::{pattern, slot_lets};

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `build_inline_component`; a `standalone` component is its fragment's only node, so
    /// it needs no comment to end it.
    pub(super) fn component(
        &mut self,
        identifier: CompilerNodeIdentifier,
        standalone: bool,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("a component element")
        };
        let mut parts = Vec::new();
        let mut custom_properties = Vec::new();
        let mut promises = Promises::default();
        self.push_props(element, &mut parts, &mut custom_properties, &mut promises);
        let (mut declarations, snippets) =
            child_snippets(tree, self.javascript, element.children, |snippet| {
                self.snippet_declaration(snippet)
            })?;
        let default = DefaultSlot::of(
            tree,
            self.javascript,
            self.source_text,
            element,
            Target::Server,
        );
        // A development build refuses to print the default slot's snippet as a string.
        let dev = self.development.dev;
        let children = move |callback| {
            if dev {
                b.runtime("prevent_snippet_stringification", [callback])
            } else {
                callback
            }
        };
        let callbacks = self.slot_callbacks(identifier, element);
        push_children(b, &mut parts, &snippets, callbacks, default, children)?;
        let props = props_expression(b, parts, Target::Server);
        let callee = callee(tree, self.javascript, self.res, identifier);
        let read = || callee.read(|e| self.expression(e));
        let function = read().unwrap_or_else(|| b.id(self.component_name));
        let statement = b.statement(b.call(function, [b.id("$$renderer"), props]));
        let dynamic = callee.is_dynamic();
        let statement = if dynamic && let Some(test) = read() {
            let consequent = b.block([
                self.push_literal(BLOCK_OPEN),
                statement,
                self.push_literal(BLOCK_CLOSE),
            ]);
            let alternate = b.block([
                self.push_literal(BLOCK_OPEN_ELSE),
                self.push_literal(BLOCK_CLOSE),
            ]);
            b.if_(test, consequent, Some(alternate))
        } else {
            statement
        };
        let statement = if declarations.is_empty() {
            statement
        } else {
            declarations.push(statement);
            b.block(declarations)
        };
        let has_custom_properties = !custom_properties.is_empty();
        let statement =
            self.wrap_custom_properties(identifier, custom_properties, statement, dynamic);
        // Not only what the props read: the client waits for a binding's target too.
        (promises.blockers).extend(&component_blockers(tree, &self.waits, element, callee));
        let waits = promises.is_async();
        template.statements(self.after_promises(promises, Child::Block, [statement]));
        if !waits && !dynamic && !standalone && !has_custom_properties {
            template.text(EMPTY_COMMENT);
        }
        Ok(())
    }

    /// The component's props, and its CSS custom properties apart.
    fn push_props(
        &mut self,
        element: &Element,
        parts: &mut Vec<Entry<'o>>,
        custom_properties: &mut Vec<ObjectPropertyKind<'o>>,
        promises: &mut Promises<'o>,
    ) {
        let b = self.b;
        for prop in props(
            self.compiler_syntax_tree.attributes(element.attributes),
            self.source_text,
            self.javascript,
        ) {
            match prop {
                Prop::Accessors(a, get, set) => {
                    let mut rewrite = self.rewrite();
                    let functions = (rewrite.expression(get), rewrite.expression(set));
                    let name = a.name.text(self.source_text);
                    // Upstream declares them first in the fragment, with the snippets.
                    let mut declarations = Vec::new();
                    push_accessors(b, parts, &mut declarations, name, functions, &self.names);
                    self.snippets.append(&mut declarations);
                }
                Prop::Value(a) => {
                    let value = self.attribute_value(a, false, false, promises);
                    let name = a.name.text(self.source_text);
                    parts.push(Entry::Property(b.init(name, value)));
                }
                Prop::CustomProperty(a) => {
                    let value = self.attribute_value(a, false, false, promises);
                    custom_properties.push(b.init(a.name.text(self.source_text), value));
                }
                Prop::Spread(e) => parts.push(Entry::Spread(self.promised(e, promises))),
                Prop::Attach(_) => {}
                Prop::Bind(a, target) => {
                    let value = self.expression(target);
                    let source = self.javascript.get_expression(target);
                    let assignment = self.rewrite().binding_assignment(
                        source,
                        crate::lower::script::Held::Proxied,
                        crate::lower::script::Bound::Built,
                    );
                    let setter = vec![b.statement(assignment), set_settled(b, false)];
                    let name = a.name.text(self.source_text);
                    push_binding(b, parts, (name, SPAN), value, setter);
                }
            }
        }
    }

    /// Upstream wraps a component with CSS custom properties in an element that holds them.
    fn wrap_custom_properties(
        &self,
        identifier: CompilerNodeIdentifier,
        custom_properties: Vec<ObjectPropertyKind<'o>>,
        statement: Statement<'o>,
        dynamic: bool,
    ) -> Statement<'o> {
        if custom_properties.is_empty() {
            return statement;
        }
        let b = self.b;
        let in_markup = self.plan.namespace(identifier) != crate::render_plan::Namespace::Svg;
        let render = b.arrow_block(b.parameters([]), [statement], false);
        let arguments = vec![
            Some(b.id("$$renderer")),
            Some(b.boolean(in_markup)),
            Some(b.object(custom_properties)),
            Some(render),
            dynamic.then(|| b.boolean(true)),
        ];
        b.statement(b.runtime_some("css_props", arguments))
    }

    /// `($$renderer, { prop, other: pattern })`: a slot's callback takes the props its `let:`
    /// directives name as one object pattern.
    fn slot_parameters(
        &self,
        component: &'o Element,
        slot: &str,
    ) -> R<ArenaBox<'o, FormalParameters<'o>>> {
        let b = self.b;
        let lets = slot_lets(
            self.compiler_syntax_tree,
            self.javascript,
            self.source_text,
            component,
            slot,
        );
        let renderer = b.parameter(b.binding("$$renderer"));
        if lets.is_empty() {
            return Ok(b.formal_parameters([renderer]));
        }
        let mut properties = Vec::with_capacity(lets.len());
        for directive in &lets {
            let (value, shorthand) = match directive.value {
                None => (b.binding(directive.prop), true),
                Some(Expression::Identifier(name)) => (
                    b.binding_at(&name.name, name.span),
                    name.name == directive.prop,
                ),
                Some(value) => (pattern(b, directive, value, true)?, false),
            };
            let key = b.key(directive.prop);
            properties.push(BindingProperty::new(SPAN, key, value, shorthand, b));
        }
        let object = BindingPattern::new_object_pattern(SPAN, b.vec(properties), None, b);
        Ok(b.formal_parameters([renderer, b.parameter(object)]))
    }
}

impl<'c, 'o> ServerCompilationContext<'c, 'o> {
    /// Each slot's callback: `($$renderer, { …props })` over the slot's content.
    fn slot_callbacks(
        &mut self,
        identifier: CompilerNodeIdentifier,
        element: &'o Element,
    ) -> impl Iterator<Item = R<SlotCallback<'c, 'o>>> {
        let plan = self.plan;
        plan.slots(identifier, element.children)
            .map(move |(name, region)| {
                let (mut body, template) = self.region_parts(region, |_| true)?;
                body.extend(template);
                Ok((name, self.slot_parameters(element, name)?, body))
            })
    }
}
