use oxc_ast::ast::{
    Expression, LogicalOperator, ObjectMethodKind, ObjectPropertyKind, PropertyKey, Statement,
};
use oxc_span::{GetSpanMut, SPAN, Span};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier, Element, ElementKind, Modifiers, NodeKind,
    Part,
};
use rsvelte_svelte_semantic::evaluate::Evaluator;
use rsvelte_svelte_semantic::resolve::BindingKind;

use super::template::Template;
use super::{ClientCompilationContext, Frag, Lists, Memo, NodeVar, R};
use crate::input::Target;
use crate::lower::Builder;
use crate::lower::builder::Runtime;
use crate::lower::component::{
    Callee, DefaultSlot, Entry, Prop, bind_this, callee, child_snippets, component_blockers,
    keyed_at, props, props_expression, push_accessors, push_binding, push_children,
};
use crate::lower::script::{Bound, Exempt, Held};
use crate::render_plan::{Namespace, slot_name};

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
        let invocation = self.invocation(identifier, element);
        let mut lets = self.let_directives(identifier, element)?;
        let fills_slot = slot_name(tree, self.source_text, element.attributes).is_some();
        let mut memo = Memo::derived();
        let mut parts = Vec::new();
        let mut accessors = Vec::new();
        let mut custom_properties = Vec::new();
        let intermediate = invocation.intermediate.as_deref();
        let ownership = self.binding_checks(element, intermediate, &mut accessors);
        let (exempt, bound) = self.writes(identifier, invocation.callee);
        for prop in props(
            tree.attributes(element.attributes),
            self.source_text,
            self.javascript,
        ) {
            self.push_prop(
                prop,
                (exempt, bound),
                &mut memo,
                &mut parts,
                &mut accessors,
                &mut custom_properties,
            );
        }
        self.push_events(
            tree.attributes(element.attributes),
            exempt,
            &mut parts,
            &mut accessors,
        );
        // A slot filler's own directives stand before it.
        let children_lets = if fills_slot {
            Vec::new()
        } else {
            std::mem::take(&mut lets)
        };
        let mut statements = self.push_slots(identifier, element, children_lets, &mut parts)?;
        let snippets = statements.len();
        let props = props_expression(b, parts, Target::Client);
        (memo.blockers).extend(&component_blockers(
            tree,
            &self.waits,
            element,
            invocation.callee,
        ));
        let stylesheet_wrapper = (!custom_properties.is_empty())
            .then(|| self.stylesheet_wrapper(identifier, memo.suspends()));
        // Upstream mounts a component with CSS custom properties in an element that holds them.
        let anchor = (stylesheet_wrapper.as_ref()).map_or_else(
            || node.id(b),
            |wrapper| self.last_child(wrapper.node(b, node)),
        );
        // Upstream checks a dynamic component's bindings each time it changes.
        let ownership = if intermediate.is_some() {
            ownership
        } else {
            statements.extend(ownership);
            b.vec([])
        };
        let call = self.instantiate(
            element,
            invocation,
            anchor,
            props,
            ownership,
            (exempt, bound),
        );
        match stylesheet_wrapper {
            None => {
                if !standalone {
                    frag.tpl.push_comment();
                }
                let start = tree.node(identifier).span.start_offset;
                let tag = Some(("componentTag", element.name.text(self.source_text)));
                statements.push(self.svelte_meta(call, start, "component", tag));
            }
            Some(wrapper) => {
                self.mount_wrapped(
                    wrapper,
                    node,
                    custom_properties,
                    call,
                    frag,
                    &mut statements,
                );
            }
        }
        let statements = self.memoized(memo, node, "$$anchor", statements, snippets, standalone);
        lists.initializer.append(&mut accessors);
        // Upstream declares a slot filler's own directives before it, where its attributes see
        // them.
        if fills_slot {
            lists.initializer.append(&mut lets);
        }
        lists
            .initializer
            .push(super::single_or_block(b, statements));
        Ok(())
    }

    /// Passes the component's children to it; returns the declarations of its snippets. The
    /// default slot's content sees the names of `lets`.
    fn push_slots(
        &mut self,
        identifier: CompilerNodeIdentifier,
        element: &'o Element,
        mut lets: Vec<Statement<'o>>,
        parts: &mut Vec<Entry<'o>>,
    ) -> R<Vec<Statement<'o>>> {
        let (b, tree) = (self.b, self.compiler_syntax_tree);
        let (statements, snippets) =
            child_snippets(tree, self.javascript, element.children, |snippet| {
                self.snippet_declaration(snippet).map(std::iter::once)
            })?;
        let default = DefaultSlot::of(
            tree,
            self.javascript,
            self.source_text,
            element,
            Target::Client,
        );
        // A development build names the component the default slot's snippet belongs to.
        let owner = self.development.dev.then(|| self.component_name.clone());
        let renderer = self.renderer;
        let children = move |callback| {
            let callback = match &owner {
                Some(owner) => b.runtime("wrap_snippet", [b.id(owner), callback]),
                None => callback,
            };
            super::renderer::snippet(b, renderer, callback)
        };
        let plan = self.plan;
        let callbacks = plan
            .slots(identifier, element.children)
            .map(|(name, region)| {
                let mut body = self.region_without(region, |_, kind| is_snippet(kind))?;
                if name == "default" && !body.is_empty() {
                    body.splice(0..0, std::mem::take(&mut lets));
                }
                Ok((name, b.parameters(["$$anchor", "$$slotProps"]), body))
            });
        push_children(b, parts, &snippets, callbacks, default, children)?;
        Ok(statements)
    }

    /// What renders the component, and the name a component that may change is bound to.
    fn invocation(&self, identifier: CompilerNodeIdentifier, element: &Element) -> Invocation {
        let callee = callee(
            self.compiler_syntax_tree,
            self.javascript,
            self.res,
            identifier,
        );
        // Upstream renders `<svelte:component>` through `$$component`, a name it never generates.
        let intermediate = match callee {
            Callee::Dynamic(_) => Some(self.names.generate(element.name.text(self.source_text))),
            Callee::This(_) => Some("$$component".to_owned()),
            Callee::Static(_) | Callee::OwnFunction => None,
        };
        Invocation {
            callee,
            intermediate,
        }
    }

    /// Which member writes of the component's attributes upstream's development `$.assign`
    /// leaves as they are, and whose binding the setters write.
    fn writes(&self, identifier: CompilerNodeIdentifier, callee: Callee) -> (Exempt, Bound) {
        let tree = self.compiler_syntax_tree;
        // Upstream visits an element's children with the element on the path, a block's through
        // its fragment.
        let in_fragment = tree.node(identifier).parent.is_none_or(|parent| {
            !matches!(&tree.node(parent).kind,
                NodeKind::Element(e) if e.kind == ElementKind::Regular)
        });
        let self_reference = matches!(callee, Callee::OwnFunction);
        let exempt = Exempt::component(
            self_reference,
            in_fragment && matches!(callee, Callee::Static(_) | Callee::Dynamic(_)),
        );
        let bound = if self_reference {
            Bound::SelfReference
        } else {
            Bound::Built
        };
        (exempt, bound)
    }

    /// The element that holds the component's CSS custom properties. One that waits has a
    /// template of its own, which is mounted once it is ready.
    fn stylesheet_wrapper(
        &self,
        identifier: CompilerNodeIdentifier,
        suspends: bool,
    ) -> StylesheetWrapper {
        let svg = self.plan.namespace(identifier) == Namespace::Svg;
        StylesheetWrapper {
            name: suspends.then(|| self.names.generate("css_wrapper")),
            namespace: self.plan.namespace(identifier),
            tag: if svg { "g" } else { "svelte-css-wrapper" },
            start: self.compiler_syntax_tree.node(identifier).span.start_offset,
        }
    }

    /// Sets the CSS custom properties on `wrapper` around `call`, which mounts the component in
    /// it.
    fn mount_wrapped(
        &mut self,
        wrapper: StylesheetWrapper,
        node: &NodeVar,
        custom_properties: Vec<ObjectPropertyKind<'o>>,
        call: Expression<'o>,
        frag: &mut Frag<'o>,
        statements: &mut Vec<Statement<'o>>,
    ) {
        let b = self.b;
        let mut own = Template::default();
        let tpl = if wrapper.name.is_some() {
            &mut own
        } else {
            &mut frag.tpl
        };
        tpl.push_element(wrapper.tag, wrapper.start, false);
        if wrapper.namespace != Namespace::Svg {
            tpl.set_prop("style", Some("display: contents".to_owned()));
        }
        tpl.push_comment();
        tpl.pop_element();
        let mounted = wrapper.name.map(|name| {
            frag.tpl.push_comment();
            let template = self.transform_template(&own, wrapper.namespace, "root", 0);
            let element = NodeVar::bare(name);
            let locations = self.hydrate_locations(&own, &template, &element);
            statements.push(element.declare(b, b.call(template, [])));
            (element, locations)
        });
        let element = mounted.as_ref().map_or(node, |(element, _)| element);
        let properties = b.thunk(b.object(custom_properties));
        statements.extend([
            b.statement(b.runtime("css_props", [element.id(b), properties])),
            b.statement(call),
            b.statement(b.runtime("reset", [element.id(b)])),
        ]);
        if let Some((element, locations)) = mounted {
            statements.extend(locations);
            statements.push(self.append(&element));
        }
    }

    /// A development build's checks of the component's bindings: `$.validate_binding` of each
    /// member it binds, into `declarations`, and the `$$ownership_validator.binding` of each prop
    /// it passes on, returned for the component's block.
    fn binding_checks(
        &self,
        element: &Element,
        intermediate: Option<&str>,
        declarations: &mut Vec<Statement<'o>>,
    ) -> oxc_allocator::Vec<'o, Statement<'o>> {
        let b = self.b;
        let mut ownership = b.vec([]);
        if !self.development.dev {
            return ownership;
        }
        for attribute in self.compiler_syntax_tree.attributes(element.attributes) {
            let AttributeValue::Bind(target) = attribute.value else {
                continue;
            };
            let source = self
                .javascript
                .get_expression(target)
                .get_inner_expression();
            if matches!(source, Expression::SequenceExpression(_)) {
                continue;
            }
            declarations.extend(self.validate_binding(attribute));
            if attribute.name.text(self.source_text) == "this"
                || self
                    .tracker
                    .ignored(attribute.span, "ownership_invalid_binding")
            {
                continue;
            }
            let mut root = source;
            while let Some(member) = root.get_inner_expression().as_member_expression() {
                root = member.object();
            }
            let Expression::Identifier(identifier) = root.get_inner_expression() else {
                continue;
            };
            let Some(symbol) = self.res.symbol(identifier) else {
                continue;
            };
            if !matches!(
                self.res.binding(symbol).kind,
                BindingKind::Property | BindingKind::BindableProperty
            ) {
                continue;
            }
            self.tracker.mutation_validation.set(true);
            let component = match (intermediate, element.name.text(self.source_text)) {
                (Some(intermediate), _) => intermediate,
                (None, "svelte:self") => &self.component_name,
                (None, name) => name,
            };
            // The prop is looked up on `$$props`, so it goes by its public name.
            let name = (self.res.binding(symbol).prop_key)
                .and_then(|key| crate::lower::javascript::prop_key(b, key))
                .unwrap_or_else(|| b.string(self.res.scoping().symbol_name(symbol)));
            let call = b.call(
                b.member(b.id("$$ownership_validator"), "binding"),
                [name, b.id(component), b.thunk(self.expression(target))],
            );
            ownership.push(b.statement(call));
        }
        ownership
    }

    /// The call that renders the component at `anchor`, through `$.component` when it may change.
    fn instantiate(
        &self,
        element: &Element,
        Invocation {
            callee,
            intermediate,
        }: Invocation,
        anchor: Expression<'o>,
        props: Expression<'o>,
        ownership: oxc_allocator::Vec<'o, Statement<'o>>,
        (exempt, bound): (Exempt, Bound),
    ) -> Expression<'o> {
        let b = self.b;
        let this = bind_this(
            self.compiler_syntax_tree.attributes(element.attributes),
            self.source_text,
        );
        let instance = |call| match this {
            // The getter and the setter are the component's own children on upstream's path.
            Some(target) => self.bind_this(
                target,
                call,
                false,
                Exempt {
                    arrow: exempt.arrow,
                    ..Exempt::NONE
                },
                bound,
            ),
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
                let body = ownership.into_iter().chain([inner]);
                let render = b.arrow_block(b.parameters(["$$anchor", &intermediate]), body, false);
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
        exempt: Exempt,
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
            let mut handler = self.directive_handler(handler, exempt, &mut lists);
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

    /// A prop as a property or a spread; memoized values become deriveds in `memo`.
    fn push_prop(
        &self,
        prop: Prop<'_>,
        (exempt, bound): (Exempt, Bound),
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
                // Upstream's path to an accessor's write runs through the sequence.
                let exempt = Exempt {
                    arrow: exempt.sequence,
                    ..Exempt::NONE
                };
                let functions = (self.callback(get, exempt), self.callback(set, exempt));
                let name = a.name.text(self.source_text);
                push_accessors(b, parts, accessors, name, functions, &self.names);
            }
            Prop::Value(a) => {
                let if_state = self.wraps_in_derived(&a.value);
                let (value, has_state) = self.value_of(a, memo, if_state, exempt);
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
                let suspension = self.suspension(e);
                parts.push(Entry::Spread(
                    if self.an.meta(e).has_state || suspension.awaits {
                        b.thunk(value)
                    } else {
                        value
                    },
                ));
            }
            Prop::Bind(a, target) => {
                let value = self.expression(target);
                let setter =
                    vec![b.statement(self.binding_assignment(target, Held::Proxied, bound))];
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

/// The element around a component with CSS custom properties.
struct StylesheetWrapper {
    /// Its variable, unless it is the node the component is mounted at.
    name: Option<String>,
    namespace: Namespace,
    tag: &'static str,
    start: u32,
}

impl StylesheetWrapper {
    /// The wrapper, which stands at `node`.
    fn node<'o>(&self, b: &Builder<'o>, node: &NodeVar) -> Expression<'o> {
        (self.name.as_deref()).map_or_else(|| node.id(b), |name| b.id(name))
    }
}

/// The hoisted children a component declares itself.
const fn is_snippet(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::Snippet(_))
}

/// How a component is called: its [`Callee`], and for one that may change, the name each of its
/// instances is called through.
struct Invocation {
    callee: Callee,
    intermediate: Option<String>,
}
