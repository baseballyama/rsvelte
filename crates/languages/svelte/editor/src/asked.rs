//! Where the corpus asks an editor feature, such as hover, as the oracle picks the places from
//! Svelte's tree.

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{
    AttributeKind, AttributeValue, Component, ElementEnd, Part, TagAttributes, TemplateNode,
    TokenType,
};

/// In each element's name and end tag, at each attribute and in its quoted text value, and after
/// the `&` of each character reference, in order.
pub(crate) fn asked(component: &Component, text: &str) -> Vec<u32> {
    let mut offsets = Vec::new();
    for node in &component.nodes {
        match node {
            TemplateNode::Text { span } => references(text, *span, &mut offsets),
            TemplateNode::Element {
                name,
                attributes,
                end,
                span,
                ..
            } => {
                let name = name.text(text);
                // Svelte's tree keeps the options apart from the markup.
                if name == "svelte:options" {
                    continue;
                }
                // It keeps the first `this` of these two as an expression, not an attribute.
                let mut dynamic = matches!(name, "svelte:element" | "svelte:component");
                offsets.push(span.start_offset + 1);
                for attribute in attributes.get(&component.attributes) {
                    if matches!(
                        attribute.kind,
                        AttributeKind::Spread | AttributeKind::Attach
                    ) {
                        continue;
                    }
                    if dynamic && attribute.name.text(text) == "this" {
                        dynamic = false;
                        continue;
                    }
                    offsets.push(attribute.span.start_offset);
                    let AttributeValue::Parts(parts) = attribute.value else {
                        continue;
                    };
                    let parts = parts.get(&component.parts);
                    if let [Part::Text(value)] = parts
                        && attribute.quoted
                    {
                        offsets.push(value.start_offset);
                    }
                    for part in parts {
                        if let Part::Text(value) = part {
                            references(text, *value, &mut offsets);
                        }
                    }
                }
                if *end == ElementEnd::EndTag {
                    end_tag(component, *span, &mut offsets);
                }
            }
            _ => {}
        }
    }
    let scripts = [&component.module, &component.instance]
        .into_iter()
        .flatten();
    let tags = scripts
        .map(|script| (script.span, &script.attributes))
        .chain(
            component
                .style
                .as_ref()
                .map(|style| (style.span, &style.attributes)),
        );
    for (span, attributes) in tags {
        offsets.push(span.start_offset + 1);
        tag_attributes(component, text, attributes, &mut offsets);
        end_tag(component, span, &mut offsets);
    }
    offsets.sort_unstable();
    offsets.dedup();
    offsets
}

fn tag_attributes(
    component: &Component,
    text: &str,
    attributes: &[TagAttributes],
    offsets: &mut Vec<u32>,
) {
    for &(name, value) in attributes {
        offsets.push(name.start_offset);
        let Some(value) = value else { continue };
        let quoted = (component.tokens.before(value.start_offset))
            .map(|before| component.tokens.get(before).kind)
            .is_some_and(|kind| matches!(kind, TokenType::DoubleQuote | TokenType::SingleQuote));
        if quoted {
            offsets.push(value.start_offset);
        }
        references(text, value, offsets);
    }
}

/// In the name of the end tag of the element `span`.
fn end_tag(component: &Component, span: Span, offsets: &mut Vec<u32>) {
    let tokens = component.tokens.within(span);
    if let Some(open) = tokens
        .iter()
        .rev()
        .find(|token| token.kind == TokenType::EndTagOpen)
    {
        offsets.push(open.span.start_offset + 2);
    }
}

/// After each `&` of `span` that a letter or digit follows.
fn references(text: &str, span: Span, offsets: &mut Vec<u32>) {
    let bytes = span.text(text).as_bytes();
    for (at, pair) in bytes.windows(2).enumerate() {
        if pair[0] == b'&' && pair[1].is_ascii_alphanumeric() {
            offsets.push(span.start_offset + at as u32 + 1);
        }
    }
}
