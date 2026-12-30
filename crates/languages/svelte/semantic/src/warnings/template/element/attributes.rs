//! The warnings and errors of an element's attributes and directives.

use oxc_ast::ast::Expression;
use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::names::PASSIVE_EVENTS;
use rsvelte_svelte_syntax::syntax_tree::{Attribute, AttributeKind, AttributeValue, Part, Range};
use rsvelte_typescript_tree::{ExpressionIdentifier, document_span};

use super::super::super::{TransitionDirections, error, warning};
use super::super::Template;
use super::Tag;

impl Template<'_> {
    /// `check_global_event_reference`: `{onclick}` with no `onclick` declared, which reads the
    /// global handler.
    pub(in super::super) fn global_event_reference(&mut self, at: u32, attribute: &Attribute) {
        let component = self.context.component;
        let name = attribute.name.text(self.context.source);
        let global = expression(attribute, component).is_some_and(|e| {
            matches!(component.javascript.get_expression(e), Expression::Identifier(identifier)
                if identifier.name == name && self.context.resolution.symbol(identifier).is_none())
        });
        if global {
            let message = format!(
                "You are referencing `globalThis.{name}`. Did you forget to declare a variable \
                    with that name?"
            );
            self.warn(
                at,
                warning("attribute_global_event_reference", &message, attribute.span),
            );
        }
    }

    /// `validate_element`'s warnings, attribute by attribute.
    pub(super) fn validate_element(
        &mut self,
        at: u32,
        tag: Tag,
        name: &str,
        attributes: Range,
        slot_owner: bool,
    ) {
        let component = self.context.component;
        let source = self.context.source;
        let custom = tag == Tag::Regular
            && (name.contains('-')
                || component
                    .attributes(attributes)
                    .iter()
                    .any(|a| a.kind == AttributeKind::Attribute && a.name.text(source) == "is"));
        let mut class_directive = false;
        for attribute in component.attributes(attributes) {
            // One `class` attribute replaces all of an element's `class:` directives.
            if attribute.kind == AttributeKind::Class && !class_directive {
                class_directive = true;
                self.warn(at, warning(
                    "class_directive_deprecated",
                    "`class:` directives are deprecated. Use a `class` attribute with an object or \
                        array instead",
                    attribute.span,
                ));
            }
            if attribute.kind != AttributeKind::Attribute {
                continue;
            }
            let attribute_name = attribute.name.text(source);
            if self.context.runes && custom {
                self.quoted(at, attribute);
            }
            if attribute_name.len() > 2 && attribute_name.starts_with("on") {
                self.global_event_reference(at, attribute);
            }
            if attribute_name == "slot" && slot_owner {
                self.slot_deprecated(at, attribute);
            }
            if attribute_name == "is" && !self.context.custom_renderer {
                self.warn(
                    at,
                    warning(
                        "attribute_avoid_is",
                        "The \"is\" attribute is not supported cross-browser and should be avoided",
                        attribute.span,
                    ),
                );
            }
            let right = match attribute_name {
                "className" => Some("class"),
                "htmlFor" => Some("for"),
                _ => None,
            };
            if let Some(right) = right.filter(|_| !self.context.custom_renderer) {
                let message = format!(
                    "'{attribute_name}' is not a valid HTML attribute. Did you mean '{right}'?"
                );
                self.warn(
                    at,
                    warning("attribute_invalid_property_name", &message, attribute.span),
                );
            }
            self.colon(at, attribute);
        }
    }

    /// `visit_component`'s warnings of each attribute.
    pub(super) fn validate_component(
        &mut self,
        at: u32,
        name: &str,
        attributes: Range,
        slot_owner: bool,
    ) {
        let component = self.context.component;
        for attribute in component.attributes(attributes) {
            // The parser takes `<svelte:component this>` out of the attributes.
            let this =
                name == "svelte:component" && attribute.name.text(self.context.source) == "this";
            if attribute.kind != AttributeKind::Attribute || this {
                continue;
            }
            if self.context.runes {
                self.quoted(at, attribute);
            }
            self.colon(at, attribute);
            if slot_owner && attribute.name.text(self.context.source) == "slot" {
                self.slot_deprecated(at, attribute);
            }
        }
    }

    /// Whether `attributes` hold a `let:` directive.
    pub(in super::super) fn has_let(&self, attributes: Range) -> bool {
        (self.context.component.attributes(attributes).iter()).any(|a| a.kind == AttributeKind::Let)
    }

    /// `warn_slot_attribute` of the `slot` attribute among `attributes`.
    pub(in super::super) fn slot_attribute(&mut self, at: u32, attributes: Range) {
        let component = self.context.component;
        let slot = (component.attributes(attributes).iter()).find(|a| {
            a.kind == AttributeKind::Attribute && a.name.text(self.context.source) == "slot"
        });
        if let Some(slot) = slot {
            self.slot_deprecated(at, slot);
        }
    }

    /// `slot_attribute_deprecated`, for a `slot` whose value is text: any other value is an
    /// error, which stops the compiler.
    fn slot_deprecated(&mut self, at: u32, attribute: &Attribute) {
        let component = self.context.component;
        let text = matches!(attribute.value, AttributeValue::Parts(parts)
            if matches!(component.parts(parts), [Part::Text(_)]));
        if text {
            self.warn(at, warning(
                "slot_attribute_deprecated",
                "Using the `slot` attribute to pass content to a component is deprecated. Use a \
                    `{#snippet ...}` block instead",
                attribute.span,
            ));
        }
    }

    /// `attribute_quoted`: a value that is one quoted expression.
    fn quoted(&mut self, at: u32, attribute: &Attribute) {
        if attribute.quoted && expression(attribute, self.context.component).is_some() {
            self.warn(
                at,
                warning(
                    "attribute_quoted",
                    "Quoted attributes on components and custom elements will be stringified in a \
                    future version of Svelte. If this isn't what you want, remove the quotes",
                    attribute.span,
                ),
            );
        }
    }

    /// `attribute_illegal_colon`.
    fn colon(&mut self, at: u32, attribute: &Attribute) {
        let name = attribute.name.text(self.context.source);
        if name.contains(':')
            && !["xmlns:", "xlink:", "xml:"]
                .iter()
                .any(|p| name.starts_with(p))
        {
            self.warn(
                at,
                warning(
                    "attribute_illegal_colon",
                    "Attributes should not contain ':' characters to prevent ambiguity with Svelte \
                    directives",
                    attribute.span,
                ),
            );
        }
    }

    /// The directives' own visitors: `on:`, `use:`, `let:` and `bind:`.
    pub(super) fn directives(&mut self, attributes: Range, tag: Tag, name: &str) {
        let component = self.context.component;
        let source = self.context.source;
        let element = matches!(tag, Tag::Regular | Tag::Dynamic);
        let mut first_let = name != "svelte:fragment";
        for attribute in component.attributes(attributes) {
            let at = attribute.span.start_offset;
            if element {
                self.event_syntaxes(attribute);
            }
            match attribute.kind {
                AttributeKind::On => {
                    let Some(event) = attribute.directive_name(&component.modifiers) else {
                        continue;
                    };
                    let message = event_message(
                        event.text(source),
                        component.modifiers(attribute.modifiers),
                        source,
                        !matches!(attribute.value, AttributeValue::True),
                        tag == Tag::Component,
                    );
                    self.warn(
                        at,
                        warning("event_directive_deprecated", &message, attribute.span),
                    );
                }
                AttributeKind::Use if tag != Tag::Component => self.warn(at, warning(
                    "action_deprecated",
                    "Actions (`use:`) are deprecated. Use attachments (`{@attach ...}`) instead",
                    attribute.span,
                )),
                // One warning per slot: the first `let:` stands for the others.
                AttributeKind::Let if first_let => {
                    first_let = false;
                    self.warn(at, warning(
                        "let_directive_deprecated",
                        "`let:` directives are deprecated. Use snippet parameters instead",
                        attribute.span,
                    ));
                }
                AttributeKind::Bind => {
                    let Some(value) = expression(attribute, component) else {
                        continue;
                    };
                    let named = attribute
                        .directive_name(&component.modifiers)
                        .map(|n| n.text(source));
                    if named == Some("this") {
                        let at = component.javascript.get_expression(value).span();
                        self.bind_this.push((document_span(at), self.blocks > 0));
                    }
                    self.each_rest_binding(at, value);
                }
                _ => {}
            }
        }
    }

    /// The first attribute error upstream's `validate_element` (for an element) or
    /// `visit_component` raises: `attribute_invalid_sequence_expression` in runes mode, for a
    /// comma-separated value whose nearest `(` or `{` before it is the `{`, and on an element
    /// `transition_duplicate` or `transition_conflict`.
    pub(super) fn attribute_errors(&mut self, at: Span, attributes: Range, element: bool) {
        let component = self.context.component;
        let bytes = self.context.source.as_bytes();
        let mut transitions = TransitionDirections::default();
        for attribute in component.attributes(attributes) {
            let found = match attribute.kind {
                AttributeKind::Attribute if self.context.runes => {
                    let Some(value) = expression(attribute, component) else {
                        continue;
                    };
                    let Expression::SequenceExpression(sequence) =
                        component.javascript.get_expression(value)
                    else {
                        continue;
                    };
                    let start = sequence.span.start as usize;
                    let opener = bytes[..start]
                        .iter()
                        .rev()
                        .find(|&&b| b == b'(' || b == b'{');
                    (opener == Some(&b'{')).then(|| {
                        error(
                            "attribute_invalid_sequence_expression",
                            "Comma-separated expressions are not allowed as attribute/directive \
                                values in runes mode, unless wrapped in parentheses",
                            document_span(sequence.span),
                        )
                    })
                }
                AttributeKind::Transition { intro, outro } if element => {
                    transitions.visit(intro, outro, attribute.span)
                }
                _ => None,
            };
            if let Some(found) = found {
                self.error(at, found);
                return;
            }
        }
    }

    /// Upstream's `event_directive_node` and `uses_event_attributes`, on an element's attribute.
    fn event_syntaxes(&mut self, attribute: &Attribute) {
        let component = self.context.component;
        match attribute.kind {
            AttributeKind::On => {
                if self.event_directive.is_none()
                    && let Some(name) = attribute.directive_name(&component.modifiers)
                {
                    self.event_directive = Some((attribute.span, name));
                }
            }
            AttributeKind::Attribute
                if attribute.name.text(self.context.source).starts_with("on")
                    && matches!(attribute.value, AttributeValue::Parts(parts)
                        if matches!(component.parts(parts), [Part::Expression { .. }])) =>
            {
                self.event_attributes = true;
            }
            _ => {}
        }
    }

    /// `bind_invalid_each_rest`: a binding to a name an `{#each}` rest element declares.
    fn each_rest_binding(&mut self, at: u32, value: ExpressionIdentifier) {
        let mut object = self.context.component.javascript.get_expression(value);
        while let Some(member) = object.as_member_expression() {
            object = member.object();
        }
        let Expression::Identifier(identifier) = object else {
            return;
        };
        let resolution = self.context.resolution;
        let Some(symbol) = resolution.symbol(identifier) else {
            return;
        };
        if !self.each_rest.contains(&symbol) {
            return;
        }
        let scoping = resolution.scoping();
        let declared = scoping.symbol_span(symbol);
        let name = scoping.symbol_name(symbol);
        let message = format!(
            "The rest operator (...) will create a new object and binding '{name}' with the \
                original object will not work"
        );
        self.warn(
            at,
            warning("bind_invalid_each_rest", &message, document_span(declared)),
        );
    }
}

/// `event_directive_deprecated`'s message for `on:{name}` with `modifiers`, a handler or none,
/// on a component or not.
fn event_message(
    name: &str,
    modifiers: &[Span],
    source: &str,
    handler: bool,
    on_component: bool,
) -> String {
    let has = |wanted: &str| modifiers.iter().any(|m| m.text(source) == wanted);
    let capture = has("capture");
    let passive = has("passive");
    let nonpassive = has("nonpassive") || (PASSIVE_EVENTS.contains(&name) && has("preventDefault"));
    if passive || nonpassive {
        let capture = if capture { ", capture: true" } else { "" };
        let options = format!("{{ passive: {passive}{capture} }}");
        return if handler {
            format!(
                "Using `on:{name}` to listen to the {name} event is deprecated. Use `on` from \
                    `svelte/events` with `{options}` instead"
            )
        } else {
            format!(
                "Using `on:{name}` to forward events is deprecated. Pass a callback prop to `on` \
                    from `svelte/events` with `{options}` instead"
            )
        };
    }
    if handler && on_component {
        return format!(
            "Using `on:{name}` to listen to component events is deprecated. Use a callback prop \
                instead"
        );
    }
    let capture = if capture { "capture" } else { "" };
    if handler {
        format!(
            "Using `on:{name}` to listen to the {name} event is deprecated. Use the event \
                attribute `on{name}{capture}` instead"
        )
    } else {
        format!(
            "Using `on:{name}` to forward events is deprecated. Accept and forward a callback \
                prop such as `on{name}{capture}` instead"
        )
    }
}

/// The expression of an attribute whose value is one expression.
fn expression(
    attribute: &Attribute,
    component: &rsvelte_svelte_syntax::syntax_tree::Component,
) -> Option<ExpressionIdentifier> {
    match attribute.value {
        AttributeValue::Parts(parts) => match component.parts(parts) {
            [Part::Expression { expression, .. }] => Some(*expression),
            _ => None,
        },
        AttributeValue::True => None,
    }
}
