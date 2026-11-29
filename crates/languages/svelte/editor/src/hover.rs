//! What an editor shows over a component's markup, as the official Svelte language server shows it.
//!
//! The server's HTML part shows the documentation of an element, an attribute or a value, or what
//! a character reference stands for.

use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_svelte_syntax::syntax_tree::{
    AttributeKind, AttributeValue, Component, ElementEnd, Part, TemplateNode, TokenType,
};
use sha2::{Digest, Sha256};

use crate::elements::{self, Entry};
use crate::outline::{self, Item};

/// The identifier of the task that writes the hovers at the places the oracle asks at.
pub const TASK: &str = "svelte.hover/default";

#[derive(Debug, PartialEq, Eq)]
pub struct Hover {
    pub contents: Contents,
    pub span: Span,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Contents {
    /// Documentation, in markdown where the editor shows it.
    Markup { markdown: bool, value: String },
    /// A sentence, as the server gives for a character reference.
    Text(String),
}

/// The hover at byte `offset` of `text`, the source of `component`; `markdown` when the editor
/// shows markdown.
#[must_use]
pub fn hover(component: &Component, text: &str, offset: u32, markdown: bool) -> Option<Hover> {
    let element = element_at(component, text, offset)?;
    let tag = element.name.text(text);
    // The server leaves components to the TypeScript part.
    if tag.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    if let Some((end_tag, end_name)) = element.end_tag
        && offset >= end_tag
    {
        return contains(end_name, offset).then(|| tag_hover(tag, end_name, markdown))?;
    }
    if contains(element.name, offset) {
        return tag_hover(tag, element.name, markdown);
    }
    if let Some(attribute) = element.attributes.iter().find(|a| contains(a.name, offset)) {
        let name = attribute.name.text(text);
        let found = elements::attributes(tag).filter(|a| a.entry.name == name && a.entry.described);
        return documented(found.map(|a| &a.entry), attribute.name, markdown);
    }
    // After an `&`, the server answers only what a character reference stands for.
    if let Some(reference) = reference_at(text, offset) {
        return entity_hover(text, reference);
    }
    let attribute = (element.attributes.iter())
        .find(|a| a.value.is_some_and(|value| contains(value, offset)))?;
    let value_span = attribute.value?;
    let value = trim_quotes(value_span.text(text));
    let found = elements::values(tag, attribute.name.text(text))
        .filter(|entry| entry.name == value && entry.described);
    documented(found, value_span, markdown)
}

/// An element the server reads, with the parts of its tags.
struct Element {
    name: Span,
    /// Where its end tag starts, and the name in it.
    end_tag: Option<(u32, Span)>,
    attributes: Vec<TagAttribute>,
}

struct TagAttribute {
    name: Span,
    /// A text value as written, its quotes included.
    value: Option<Span>,
}

/// The innermost element whose text holds `offset`, past its first byte, as the server finds it.
fn element_at(component: &Component, text: &str, offset: u32) -> Option<Element> {
    let mut found = None;
    let mut items = outline::top_level(component, text);
    loop {
        let candidate = (items.iter().rev())
            .filter_map(|item| span_of(component, *item).map(|span| (item, span)))
            .find(|(_, span)| span.start_offset < offset);
        let Some((&item, _)) = candidate.filter(|(_, span)| offset <= span.end_offset) else {
            return found;
        };
        found = Some(describe(component, item));
        items = match item {
            Item::Node(id) => match &component.nodes[id as usize] {
                TemplateNode::Element { children, .. } => {
                    outline::within(component, text, *children)
                }
                _ => return found,
            },
            Item::Tag { .. } => return found,
        };
    }
}

/// The text of an element of the outline; `None` for a comment, which the server does not read
/// as a node.
fn span_of(component: &Component, item: Item<'_>) -> Option<Span> {
    match item {
        Item::Tag { span, .. } => Some(span),
        Item::Node(id) => match &component.nodes[id as usize] {
            TemplateNode::Element { span, .. } => Some(*span),
            _ => None,
        },
    }
}

fn describe(component: &Component, item: Item<'_>) -> Element {
    match item {
        Item::Tag { span, attributes } => {
            let tokens = component.tokens.within(span);
            let name = (tokens.iter())
                .find(|token| token.kind == TokenType::TagName)
                .map_or(span, |token| token.span);
            let attributes = (attributes.iter())
                .map(|&(name, value)| TagAttribute {
                    name,
                    value: value.map(|value| quoted(component, value)),
                })
                .collect();
            Element {
                name,
                end_tag: end_tag(component, span),
                attributes,
            }
        }
        Item::Node(id) => {
            let TemplateNode::Element {
                name,
                attributes,
                end,
                span,
                ..
            } = &component.nodes[id as usize]
            else {
                unreachable!("the outline holds elements and comments, and comments have no span")
            };
            let attributes = (attributes.get(&component.attributes).iter())
                // The server reads `{id}` as an attribute named `{id}`, which no data describes.
                .filter(|a| match a.kind {
                    AttributeKind::Attribute => !a.shorthand,
                    AttributeKind::Spread | AttributeKind::Attach => false,
                    _ => true,
                })
                .map(|a| TagAttribute {
                    name: a.name,
                    value: text_value(component, a.value, a.quoted, a.span),
                })
                .collect();
            Element {
                name: *name,
                end_tag: (*end == ElementEnd::EndTag)
                    .then(|| end_tag(component, *span))
                    .flatten(),
                attributes,
            }
        }
    }
}

/// The value of an attribute when it is one text, with its quotes.
fn text_value(
    component: &Component,
    value: AttributeValue,
    quoted: bool,
    attribute: Span,
) -> Option<Span> {
    let AttributeValue::Parts(parts) = value else {
        return None;
    };
    let [Part::Text(span)] = parts.get(&component.parts) else {
        return None;
    };
    if !quoted {
        return Some(*span);
    }
    let tokens = component.tokens.within(attribute);
    let is_quote =
        |kind: TokenType| matches!(kind, TokenType::DoubleQuote | TokenType::SingleQuote);
    let open = tokens.iter().find(|token| is_quote(token.kind))?;
    let close = tokens.iter().rev().find(|token| is_quote(token.kind))?;
    Some(open.span.to(close.span))
}

/// A script's or style sheet's attribute value with the quotes around it, where it has them.
fn quoted(component: &Component, value: Span) -> Span {
    let around = Span::new(value.start_offset.saturating_sub(1), value.end_offset + 1);
    let tokens = component.tokens.within(around);
    let is_quote =
        |kind: TokenType| matches!(kind, TokenType::DoubleQuote | TokenType::SingleQuote);
    match (tokens.first(), tokens.last()) {
        (Some(open), Some(close))
            if is_quote(open.kind) && is_quote(close.kind) && open != close =>
        {
            open.span.to(close.span)
        }
        _ => value,
    }
}

/// Where the end tag of the element `span` starts, and its name.
fn end_tag(component: &Component, span: Span) -> Option<(u32, Span)> {
    let tokens = component.tokens.within(span);
    let open = tokens
        .iter()
        .rposition(|token| token.kind == TokenType::EndTagOpen)?;
    let name = tokens[open..]
        .iter()
        .find(|token| token.kind == TokenType::TagName)?;
    Some((tokens[open].span.start_offset, name.span))
}

const fn contains(span: Span, offset: u32) -> bool {
    span.start_offset <= offset && offset <= span.end_offset
}

/// The documentation of the element `tag`, which the server shows even when it is empty.
fn tag_hover(tag: &str, span: Span, markdown: bool) -> Option<Hover> {
    let entry = elements::element(tag)?;
    let value = entry.documentation(markdown).unwrap_or_default();
    Some(Hover {
        contents: Contents::Markup { markdown, value },
        span,
    })
}

/// The documentation of the last of `entries`, as the server keeps the last match.
fn documented<'e>(
    entries: impl Iterator<Item = &'e Entry>,
    span: Span,
    markdown: bool,
) -> Option<Hover> {
    let value = entries.last()?.documentation(markdown)?;
    Some(Hover {
        contents: Contents::Markup { markdown, value },
        span,
    })
}

/// The letters and digits around `offset` after an `&`, with the `;` after them where there is one.
fn reference_at(text: &str, offset: u32) -> Option<Span> {
    let bytes = text.as_bytes();
    let offset = offset as usize;
    let start = bytes[..offset]
        .iter()
        .rposition(|b| !b.is_ascii_alphanumeric())
        .map_or(0, |at| at + 1);
    let end = offset
        + bytes[offset..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric())
            .count();
    if start == 0 || bytes[start - 1] != b'&' {
        return None;
    }
    let semicolon = bytes.get(end) == Some(&b';');
    Some(Span::new(
        start as u32,
        (end + usize::from(semicolon)) as u32,
    ))
}

/// What the character reference `reference` stands for; `None` when it names none.
fn entity_hover(text: &str, reference: Span) -> Option<Hover> {
    let name = reference.text(text);
    let name = format!("{};", name.strip_suffix(';').unwrap_or(name));
    let (_, value) = elements::entity(&name)?;
    let code = value.encode_utf16().next()?;
    Some(Hover {
        contents: Contents::Text(format!(
            "Character entity representing '{value}', unicode equivalent 'U+{code:04X}'"
        )),
        span: reference,
    })
}

/// A value without the quote at each end, as the server compares it.
fn trim_quotes(value: &str) -> &str {
    let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
    value.strip_suffix(['"', '\'']).unwrap_or(value)
}

#[derive(Debug)]
pub(crate) struct Hovers;

impl Task for Hovers {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        // The oracle picks the places from the compiler's tree, so it has none where that fails.
        if let Err(error) = rsvelte_svelte_syntax::fully_parsed(context) {
            out.diagnostics.push(error.clone());
            return;
        }
        match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => {
                let text = context.source_text();
                out.file("hover.txt", listed(component, text));
            }
            Err(error) => out.diagnostics.push(error.clone()),
        }
    }
}

/// Each hover at the places [`asked`] picks, a line each: where it was asked, the text it covers,
/// its kind and the sha256 of its contents, as the oracle writes them.
fn listed(component: &Component, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let mut out = String::new();
    for offset in asked::asked(component, text) {
        let Some(Hover { contents, span }) = hover(component, text, offset, true) else {
            continue;
        };
        let (kind, value) = match &contents {
            Contents::Markup {
                markdown: true,
                value,
            } => ("markdown", value),
            Contents::Markup {
                markdown: false,
                value,
            } => ("plaintext", value),
            Contents::Text(value) => ("text", value),
        };
        let (start, end) = (at(span.start_offset), at(span.end_offset));
        // Writing to a `String` cannot fail.
        _ = write!(out, "{} {start}-{end} {kind} ", at(offset));
        for byte in &Sha256::digest(value.as_bytes())[..8] {
            _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    out
}

mod asked;

#[cfg(test)]
mod tests;
