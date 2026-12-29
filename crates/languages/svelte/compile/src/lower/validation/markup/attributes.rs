//! Upstream's checks of the attributes an element or a component writes in its start tag.

use oxc_ast::ast::Expression;
use oxc_span::GetSpan;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, Element, ElementKind, MetadataTag, Modifiers, Node, NodeKind, Part,
};
use rsvelte_svelte_semantic::warnings::TransitionDirections;
use rsvelte_typescript_tree::{ExpressionIdentifier, document_span};
use rustc_hash::FxHashSet;

use super::{Owner, lets, slots};
use crate::input::CompileInput;
use crate::lower::attributes::is_directive;
use crate::lower::invalid;

/// An element or a component whose attributes [`Self::check`] reads.
pub(super) struct StartTag<'i, 'a> {
    pub input: &'i CompileInput<'a>,
    pub el: &'a Element,
    pub node: &'a Node,
    pub parent: Option<&'a NodeKind>,
    pub owner: Option<Owner>,
}

impl<'a> StartTag<'_, 'a> {
    /// The first error of the attributes in the order they are written, each with all its checks
    /// before the next, as upstream's `validate_element`, `visit_component` and `SvelteFragment`
    /// raise it. `slots` holds the slots the component's earlier children fill.
    pub(super) fn check(&self, slots: &mut FxHashSet<&'a str>) -> Result<(), Diagnostic> {
        let tree = self.input.component.compiler_syntax_tree;
        let attributes = tree.attributes(self.el.attributes);
        match self.el.kind {
            ElementKind::Regular | ElementKind::Metadata(Some(MetadataTag::Element)) => {
                let mut directives = Directives::default();
                // Upstream checks the start tag's attributes before it moves a `<textarea>`'s
                // content into a `value`.
                let written = |a: &&Attribute| a.span.end_offset <= self.el.start_tag.end_offset;
                for a in attributes.iter().take_while(written) {
                    self.element(a, &mut directives)?;
                    self.slot(a, slots)?;
                }
            }
            ElementKind::Metadata(Some(MetadataTag::Fragment)) => {
                for a in attributes {
                    lets::fragment(a)?;
                    self.slot(a, slots)?;
                }
            }
            kind if kind.renders_component() => {
                for a in attributes {
                    self.component(a)?;
                    self.slot(a, slots)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Upstream `validate_element`'s checks of `a`, but a `slot`'s.
    fn element(&self, a: &Attribute, directives: &mut Directives) -> Result<(), Diagnostic> {
        match a.value {
            AttributeValue::Animate { .. } => self.animation(a, &mut directives.animated),
            AttributeValue::Transition { intro, outro, .. } => {
                (directives.transitions.visit(intro, outro, a.span)).map_or(Ok(()), Err)
            }
            AttributeValue::On { modifiers, .. } => event_modifiers(a, modifiers),
            _ if is_directive(&a.value) => Ok(()),
            _ => self.plain(a),
        }
    }

    /// An unquoted value of several parts, a bare sequence, a name no element takes, and an `on…`
    /// attribute that is not an expression.
    fn plain(&self, a: &Attribute) -> Result<(), Diagnostic> {
        unquoted_sequence(a)?;
        if let AttributeValue::Expression { expression, .. } = a.value {
            self.sequence(expression)?;
        }
        let name = a.name.text(self.input.component.source_text);
        if is_invalid_attribute_name(name) {
            return invalid(
                "attribute_invalid_name",
                format!("'{name}' is not a valid attribute name"),
                a.span,
            );
        }
        if name.len() > 2
            && name.starts_with("on")
            && matches!(
                a.value,
                AttributeValue::Boolean
                    | AttributeValue::Static(_)
                    | AttributeValue::Interpolated(_)
            )
        {
            return invalid(
                "attribute_invalid_event_handler",
                "Event attribute must be a JavaScript expression, not a string",
                a.span,
            );
        }
        Ok(())
    }

    /// Upstream's component checks of an attribute: a directive's kind, an `on:` modifier but one
    /// `once`, an unquoted value of several parts, and a bare sequence.
    fn component(&self, a: &Attribute) -> Result<(), Diagnostic> {
        match a.value {
            AttributeValue::Use { .. }
            | AttributeValue::Transition { .. }
            | AttributeValue::Animate { .. }
            | AttributeValue::Style { .. }
            | AttributeValue::Class(_) => invalid(
                "component_invalid_directive",
                "This type of directive is not valid on components",
                a.span,
            ),
            AttributeValue::On { modifiers, .. }
                if ![Modifiers::default(), Modifiers::ONCE].contains(&modifiers) =>
            {
                invalid(
                    "event_handler_invalid_component_modifier",
                    "Event modifiers other than 'once' can only be used on DOM elements",
                    a.span,
                )
            }
            AttributeValue::Expression { expression, .. } | AttributeValue::Attach(expression) => {
                self.sequence(expression)
            }
            _ => unquoted_sequence(a),
        }
    }

    /// Upstream's `attribute_invalid_sequence_expression`: a sequence without parentheses of its
    /// own.
    fn sequence(&self, expression: ExpressionIdentifier) -> Result<(), Diagnostic> {
        let javascript = self.input.component.javascript;
        let expression = javascript.get_expression(expression);
        let span = expression.span();
        if matches!(expression, Expression::SequenceExpression(_))
            && javascript.parentheses(span) == 0
        {
            return invalid(
                "attribute_invalid_sequence_expression",
                "Comma-separated expressions are not allowed as attribute/directive values in \
                runes mode, unless wrapped in parentheses",
                document_span(span),
            );
        }
        Ok(())
    }

    /// Upstream's `validate_slot_attribute`, when `a` is a `slot`.
    fn slot(&self, a: &'a Attribute, slots: &mut FxHashSet<&'a str>) -> Result<(), Diagnostic> {
        if is_directive(&a.value) || a.name.text(self.input.component.source_text) != "slot" {
            return Ok(());
        }
        if matches!(self.parent, Some(NodeKind::Snippet(_))) {
            return slots::check(self.input, a, None, slots);
        }
        let in_custom_element = match self.owner {
            Some(Owner::Component(component)) if self.node.parent == Some(component) => {
                return slots::check(self.input, a, Some(component), slots);
            }
            Some(Owner::Component(_)) | None => false,
            Some(Owner::Element) => true,
        };
        if in_custom_element || self.el.kind.renders_component() {
            return Ok(());
        }
        invalid(
            "slot_attribute_invalid_placement",
            "Element with a slot='...' attribute must be a child of a component or a descendant of \
                a custom element",
            a.span,
        )
    }

    /// Upstream's `animate:` checks: the element is the one child of a keyed `{#each}`, with one
    /// such directive.
    fn animation(&self, a: &Attribute, animated: &mut bool) -> Result<(), Diagnostic> {
        const PLACEMENT: &str = "An element that uses the `animate:` directive must be the only \
            child of a keyed `{#each ...}` block";
        let tree = self.input.component.compiler_syntax_tree;
        let source = self.input.component.source_text;
        let Some(NodeKind::Each(each)) = self.parent else {
            return invalid("animation_invalid_placement", PLACEMENT, a.span);
        };
        if each.key.is_none() {
            return invalid(
                "animation_missing_key",
                format!("{PLACEMENT}. Did you forget to add a key to your each block?"),
                a.span,
            );
        }
        let children = (tree.children(each.body).iter())
            .map(|&child| &tree.node(child).kind)
            .filter(|kind| {
                !matches!(
                    kind,
                    NodeKind::Comment { .. }
                        | NodeKind::Const { .. }
                        | NodeKind::Declaration { .. }
                ) && !kind.is_blank_text(source)
            })
            .count();
        if children > 1 {
            return invalid("animation_invalid_placement", PLACEMENT, a.span);
        }
        if std::mem::replace(animated, true) {
            return invalid(
                "animation_duplicate",
                "An element can only have one 'animate' directive",
                a.span,
            );
        }
        Ok(())
    }
}

/// What an element's earlier directives take.
#[derive(Default)]
struct Directives {
    animated: bool,
    transitions: TransitionDirections,
}

/// The `on:` modifiers an element takes.
fn event_modifiers(a: &Attribute, modifiers: Modifiers) -> Result<(), Diagnostic> {
    if modifiers.contains(Modifiers::NOT_AN_EVENT_MODIFIER) {
        return invalid(
            "event_handler_invalid_modifier",
            "Valid event modifiers are preventDefault, stopPropagation, \
                stopImmediatePropagation, capture, once, passive, nonpassive, self or trusted",
            a.span,
        );
    }
    for (conflict, name) in [
        (Modifiers::PASSIVE_AND_NONPASSIVE, "nonpassive"),
        (Modifiers::PASSIVE_AND_PREVENT_DEFAULT, "preventDefault"),
    ] {
        if modifiers.contains(conflict) {
            return invalid(
                "event_handler_invalid_modifier_combination",
                format!("The 'passive' and '{name}' modifiers cannot be used together"),
                a.span,
            );
        }
    }
    Ok(())
}

/// Upstream's `regex_illegal_attribute_character`.
fn is_invalid_attribute_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
        || name.contains(|c| "^$@%&#?!|()[]{}*+~;".contains(c))
}

/// Upstream's `attribute_unquoted_sequence`: a value of text and expressions needs quotes, which
/// put its last part's end before the attribute's.
fn unquoted_sequence(a: &Attribute) -> Result<(), Diagnostic> {
    let AttributeValue::Interpolated(parts) = &a.value else {
        return Ok(());
    };
    let last_end = |part: &Part| match *part {
        Part::Text(span) | Part::Expression { span, .. } => span.end_offset,
    };
    if parts.len() > 1
        && parts
            .last()
            .is_some_and(|p| last_end(p) == a.span.end_offset)
    {
        return invalid(
            "attribute_unquoted_sequence",
            "Attribute values containing `{...}` must be enclosed in quote marks, unless the \
                value only contains the expression",
            a.span,
        );
    }
    Ok(())
}
