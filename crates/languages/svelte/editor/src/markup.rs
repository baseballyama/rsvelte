//! A component's markup as the official Svelte language server's HTML part reads it.
//!
//! It holds the elements, with the script and style tags among them, each with the parts of its
//! tags and the elements in it, and leaves blocks out.

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{
    AttributeKind, AttributeValue, Component, ElementEnd, Part, TemplateNode, TokenType,
};

use crate::outline::{self, Item};

#[derive(Debug)]
pub struct Markup {
    roots: Vec<Element>,
    /// Each `data-` attribute name, the first time it is written, in document order.
    data_attributes: Vec<Span>,
    /// Where each end tag starts and its name, empty while it is typed, in document order.
    end_tags: Vec<(u32, Span)>,
    /// Each text between tags, blocks and expressions, in document order.
    texts: Vec<Span>,
}

#[derive(Debug)]
pub(crate) struct Element {
    pub(crate) name: Span,
    pub(crate) span: Span,
    /// Where its start tag ends: after its `>`, or where the next tag starts when it has none yet.
    pub(crate) start_tag_end: u32,
    /// Its start tag has no `>` yet, as while it is typed, so the place where it ends is in it.
    pub(crate) start_tag_open: bool,
    /// Where its end tag starts, and the name in it.
    pub(crate) end_tag: Option<(u32, Span)>,
    /// Its end tag, a `/>` or being void closed it, rather than another element's tag.
    pub(crate) closed: bool,
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) children: Vec<Self>,
}

#[derive(Debug)]
pub(crate) struct Attribute {
    pub(crate) name: Span,
    /// Written `{name}`, which the server's tree names `name` and its scanner names `{name}`.
    pub(crate) shorthand: bool,
    /// Its value as written, its quotes included.
    pub(crate) value: Option<Span>,
}

impl Markup {
    #[must_use]
    pub fn new(component: &Component, text: &str) -> Self {
        let roots = outline::top_level(component, text);
        let mut markup = Self {
            roots: elements(component, text, &roots),
            data_attributes: Vec::new(),
            end_tags: end_tags(component, text),
            texts: texts(component),
        };
        let mut seen = std::collections::HashSet::new();
        let data_attributes = (markup.walk())
            .flat_map(|element| &element.attributes)
            .map(|attribute| attribute.name)
            .filter(|name| name.text(text).starts_with("data-") && seen.insert(name.text(text)))
            .collect();
        markup.data_attributes = data_attributes;
        markup
    }

    /// Whether a tag's name goes at `offset`, right after its `<`.
    #[must_use]
    pub fn starts_tag(&self, offset: u32) -> bool {
        (self.at(offset)).is_some_and(|element| offset == element.span.start_offset + 1)
    }

    /// The end tag whose `</` starts before `offset` and whose name ends at or after it.
    pub(crate) fn end_tag_at(&self, offset: u32) -> Option<(u32, Span)> {
        let before = self.end_tags.partition_point(|(start, _)| *start < offset);
        let &(start, name) = self.end_tags.get(before.checked_sub(1)?)?;
        (offset <= name.end_offset).then_some((start, name))
    }

    /// The text that `offset` is in or at the end of, unless a script or a style sheet holds it.
    pub(crate) fn text_at(&self, offset: u32, text: &str) -> Option<Span> {
        let before = (self.texts).partition_point(|span| span.start_offset < offset);
        let found = self.texts[before.checked_sub(1)?];
        let raw = self.at(offset).is_some_and(|element| {
            let tag = element.name.text(text);
            tag.eq_ignore_ascii_case("script") || tag.eq_ignore_ascii_case("style")
        });
        (offset <= found.end_offset && !raw).then_some(found)
    }

    pub(crate) fn texts(&self) -> &[Span] {
        &self.texts
    }

    pub(crate) fn data_attributes(&self) -> &[Span] {
        &self.data_attributes
    }

    /// The innermost element whose text holds `offset`, past its first byte, as `findNodeAt` finds
    /// it; `None` outside every element.
    pub(crate) fn at(&self, offset: u32) -> Option<&Element> {
        let mut found = None;
        let mut children = &self.roots;
        loop {
            let before = children.partition_point(|child| child.span.start_offset < offset);
            let Some(child) = before.checked_sub(1).map(|index| &children[index]) else {
                return found;
            };
            if offset > child.span.end_offset {
                return found;
            }
            found = Some(child);
            children = &child.children;
        }
    }

    /// The elements from the outermost to the innermost that start before `offset` and either hold
    /// it or end where their last child ends, as `findNodeBefore` walks them.
    pub(crate) fn before(&self, offset: u32) -> Vec<&Element> {
        let mut path = Vec::new();
        let mut children = &self.roots;
        loop {
            let before = children.partition_point(|child| child.span.start_offset < offset);
            let Some(child) = before.checked_sub(1).map(|index| &children[index]) else {
                return path;
            };
            path.push(child);
            let last_ends_with_it = (child.children.last())
                .is_some_and(|last| last.span.end_offset == child.span.end_offset);
            if offset >= child.span.end_offset && !last_ends_with_it {
                return path;
            }
            children = &child.children;
        }
    }

    /// Every element in document order, each before the elements in it.
    pub(crate) fn walk(&self) -> impl Iterator<Item = &Element> {
        let mut stack: Vec<&Element> = self.roots.iter().rev().collect();
        std::iter::from_fn(move || {
            let element = stack.pop()?;
            stack.extend(element.children.iter().rev());
            Some(element)
        })
    }
}

fn elements(component: &Component, text: &str, items: &[Item<'_>]) -> Vec<Element> {
    (items.iter())
        .filter_map(|&item| element(component, text, item))
        .collect()
}

fn texts(component: &Component) -> Vec<Span> {
    let mut texts: Vec<Span> = (component.nodes.iter())
        .filter_map(|node| match node {
            TemplateNode::Text { span } => Some(*span),
            _ => None,
        })
        .collect();
    texts.sort_unstable_by_key(|span| span.start_offset);
    texts
}

fn end_tags(component: &Component, text: &str) -> Vec<(u32, Span)> {
    let tokens = component.tokens.within(Span::new(0, text.len() as u32));
    (tokens.iter().enumerate())
        .filter(|(_, token)| token.kind == TokenType::EndTagOpen)
        .map(|(index, open)| {
            let after = open.span.end_offset;
            let name = (tokens.get(index + 1))
                .filter(|name| name.kind == TokenType::TagName && name.span.start_offset == after)
                .map_or_else(|| Span::new(after, after), |name| name.span);
            (open.span.start_offset, name)
        })
        .collect()
}

/// `None` for a comment, which the server does not read as an element.
fn element(component: &Component, text: &str, item: Item<'_>) -> Option<Element> {
    match item {
        Item::Tag { span, attributes } => {
            let tokens = component.tokens.within(span);
            let name = (tokens.iter())
                .find(|token| token.kind == TokenType::TagName)
                .map_or(span, |token| token.span);
            let start_tag_end = (tokens.iter())
                .find(|token| token.kind == TokenType::TagEnd)
                .map_or(span.end_offset, |token| token.span.end_offset);
            let attributes = (attributes.iter())
                .map(|&(name, value)| Attribute {
                    name,
                    shorthand: false,
                    value: value.map(|value| quoted(component, value)),
                })
                .collect();
            Some(Element {
                name,
                span,
                start_tag_end,
                start_tag_open: false,
                end_tag: end_tag(component, span),
                closed: true,
                attributes,
                children: Vec::new(),
            })
        }
        Item::Node(id) => {
            let TemplateNode::Element {
                name,
                attributes,
                children,
                start_tag,
                end,
                span,
                ..
            } = &component.nodes[id as usize]
            else {
                return None;
            };
            let attributes = (attributes.get(&component.attributes).iter())
                .filter(|a| !matches!(a.kind, AttributeKind::Spread | AttributeKind::Attach))
                .map(|a| Attribute {
                    name: a.name,
                    shorthand: a.kind == AttributeKind::Attribute && a.shorthand,
                    value: text_value(component, a.value, a.quoted, a.span),
                })
                .collect();
            let inner = outline::within(component, text, *children);
            let start_tag_open = !(component.tokens.within(*start_tag).iter())
                .any(|token| matches!(token.kind, TokenType::TagEnd | TokenType::SelfClose));
            // The loose parser ends an open start tag at its last attribute; the server's scanner
            // reads it up to the next tag.
            let (start_tag_end, span) = if start_tag_open {
                let next = (component.tokens.from_offset(start_tag.end_offset).iter())
                    .find(|token| matches!(token.kind, TokenType::TagOpen | TokenType::EndTagOpen))
                    .map_or(text.len() as u32, |token| token.span.start_offset);
                (
                    next,
                    Span::new(span.start_offset, span.end_offset.max(next)),
                )
            } else {
                (start_tag.end_offset, *span)
            };
            Some(Element {
                name: *name,
                span,
                start_tag_end,
                start_tag_open,
                end_tag: (*end == ElementEnd::EndTag)
                    .then(|| end_tag(component, span))
                    .flatten(),
                closed: !start_tag_open && matches!(end, ElementEnd::EndTag | ElementEnd::StartTag),
                attributes,
                children: elements(component, text, &inner),
            })
        }
    }
}

/// The value of an attribute as the server's scanner reads it: in quotes, with them, or unquoted
/// when it is one text.
fn text_value(
    component: &Component,
    value: AttributeValue,
    quoted: bool,
    attribute: Span,
) -> Option<Span> {
    if quoted {
        let tokens = component.tokens.within(attribute);
        let open = tokens.iter().find(|token| is_quote(token.kind))?;
        let close = tokens.iter().rev().find(|token| is_quote(token.kind))?;
        return Some(open.span.to(close.span));
    }
    let AttributeValue::Parts(parts) = value else {
        return None;
    };
    let [Part::Text(span)] = parts.get(&component.parts) else {
        return None;
    };
    Some(*span)
}

/// A script's or style sheet's attribute value with the quotes around it, where it has them.
fn quoted(component: &Component, value: Span) -> Span {
    let around = Span::new(value.start_offset.saturating_sub(1), value.end_offset + 1);
    let tokens = component.tokens.within(around);
    match (tokens.first(), tokens.last()) {
        (Some(open), Some(close))
            if is_quote(open.kind) && is_quote(close.kind) && open != close =>
        {
            open.span.to(close.span)
        }
        _ => value,
    }
}

const fn is_quote(kind: TokenType) -> bool {
    matches!(kind, TokenType::DoubleQuote | TokenType::SingleQuote)
}

/// Where the end tag of the element `span` starts, and its name.
fn end_tag(component: &Component, span: Span) -> Option<(u32, Span)> {
    let tokens = component.tokens.within(span);
    let open = (tokens.iter()).rposition(|token| token.kind == TokenType::EndTagOpen)?;
    let name = (tokens[open..].iter()).find(|token| token.kind == TokenType::TagName)?;
    Some((tokens[open].span.start_offset, name.span))
}
