//! What an editor offers and shows of Svelte's own syntax, as the official Svelte language server's
//! Svelte part does: the blocks, the tags, the event modifiers and a component's documentation.

use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::positions::Span;
use rsvelte_kernel::source::tokens::Token;
use rsvelte_svelte_syntax::syntax_tree::{
    Attribute, AttributeKind, Component, TemplateNode, TokenType,
};

use crate::completion::{Completion, Kind};
use crate::hover::{Contents, Hover};
use crate::is_javascript_space;

// Its lines are as long as the server writes them.
#[rustfmt::skip]
mod documentation;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    If,
    Each,
    Await,
    Key,
    Snippet,
}

impl Block {
    const fn of(node: &TemplateNode) -> Option<Self> {
        Some(match node {
            TemplateNode::If { .. } => Self::If,
            TemplateNode::Each { .. } => Self::Each,
            TemplateNode::Await { .. } => Self::Await,
            TemplateNode::Key { .. } => Self::Key,
            TemplateNode::Snippet { .. } => Self::Snippet,
            _ => return None,
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::If => "if",
            Self::Each => "each",
            Self::Await => "await",
            Self::Key => "key",
            Self::Snippet => "snippet",
        }
    }

    const fn documentation(self) -> &'static str {
        match self {
            Self::If => documentation::IF,
            Self::Each => documentation::EACH,
            Self::Await => documentation::AWAIT,
            Self::Key => documentation::KEY,
            Self::Snippet => documentation::SNIPPET,
        }
    }
}

/// Each block as it opens: its label, and what is typed in the braces, up to the last `}`.
const BLOCKS: &[(Block, &str, &str)] = &[
    (Block::If, "if", "if $1}\n\t$2\n{/if"),
    (Block::Each, "each", "each $1 as $2}\n\t$3\n{/each"),
    (
        Block::Await,
        "await :then",
        "await $1}\n\t$2\n{:then $3}\n\t$4\n{/await",
    ),
    (
        Block::Await,
        "await then",
        "await $1 then $2}\n\t$3\n{/await",
    ),
    (Block::Key, "key", "key $1}\n\t$2\n{/key"),
    (
        Block::Snippet,
        "snippet",
        "snippet $1($2)}\n\t$3\n{/snippet",
    ),
];

const TAGS: &[(&str, &str)] = &[
    ("html", documentation::RAW_MARKUP),
    ("debug", documentation::DEBUG),
    ("const", documentation::CONST),
    ("render", documentation::RENDER),
    ("attach", documentation::ATTACH),
];

struct Modifier {
    name: &'static str,
    description: &'static str,
    /// The modifiers it does not go with.
    conflicts: &'static [&'static str],
}

const MODIFIERS: &[Modifier] = &[
    Modifier {
        name: "preventDefault",
        description: "calls `event.preventDefault()` before running the handler",
        conflicts: &["passive"],
    },
    Modifier {
        name: "stopPropagation",
        description: "calls `event.stopPropagation()`, preventing the event reaching the next \
                      element",
        conflicts: &[],
    },
    Modifier {
        name: "passive",
        description: "improves scrolling performance on touch/wheel events (Svelte will add it \
                      automatically where it's safe to do so)",
        conflicts: &["nonpassive", "preventDefault"],
    },
    Modifier {
        name: "nonpassive",
        description: "explicitly set `passive: false`",
        conflicts: &["passive"],
    },
    Modifier {
        name: "capture",
        description: "fires the handler during the capture phase instead of the bubbling phase",
        conflicts: &[],
    },
    Modifier {
        name: "once",
        description: "remove the handler after the first time it runs",
        conflicts: &[],
    },
    Modifier {
        name: "self",
        description: "only trigger handler if `event.target` is the element itself",
        conflicts: &[],
    },
    Modifier {
        name: "trusted",
        description: "only trigger handler if event.isTrusted is true. I.e. if the event is \
                      triggered by a user action",
        conflicts: &[],
    },
];

impl Modifier {
    fn documentation(&self) -> String {
        format!(
            "`{}` event modifier\n\n{}\n\n\
             https://v4.svelte.dev/docs/element-directives#on-eventname",
            self.name, self.description
        )
    }
}

/// The completions of Svelte's syntax at byte `offset` of `text`, which `component` reads.
#[must_use]
pub fn completions(component: &Component, text: &str, offset: u32) -> Vec<Completion> {
    if let Some((sigil, word)) = word_at(component, text, offset) {
        let span = Span::new(word.start_offset, offset);
        return words(component, text, sigil, span);
    }
    if let Some((attribute, modifier)) = modifier_at(component, text, offset) {
        return modifiers(component, text, attribute, modifier, offset);
    }
    component_documentation(component, text, offset)
        .into_iter()
        .collect()
}

/// The hover of Svelte's syntax at byte `offset` of `text`, which `component` reads.
#[must_use]
pub fn hover(component: &Component, text: &str, offset: u32) -> Option<Hover> {
    if let Some((_, span)) = modifier_at(component, text, offset) {
        let found = MODIFIERS.iter().find(|m| m.name == span.text(text))?;
        return Some(shown(found.documentation(), span));
    }
    let Some(tag) = tag_at(component, text, offset) else {
        let keyword = touching(component, offset)
            .find(|token| token.kind == TokenType::BlockKeyword && token.span.text(text) == "if")?;
        return Some(shown(documentation::IF.to_owned(), keyword.span));
    };
    let name = &tag.text(text)[1..];
    let documentation = match tag.text(text).as_bytes()[0] {
        b'@' => TAGS.iter().find(|(tag, _)| *tag == name)?.1,
        b':' if matches!(name, "then" | "catch") => documentation::AWAIT,
        b':' if name == "else" => block_around(component, tag.start_offset)?.documentation(),
        _ => (BLOCKS.iter())
            .find(|(block, ..)| block.name() == name)?
            .0
            .documentation(),
    };
    Some(shown(documentation.to_owned(), tag))
}

const fn shown(value: String, span: Span) -> Hover {
    Hover {
        contents: markdown(value),
        span,
    }
}

/// The server writes this part's documentation in markdown for every editor.
const fn markdown(value: String) -> Contents {
    Contents::Markup {
        markdown: true,
        value,
    }
}

/// The token that ends at `offset` or holds it, and the one that starts there.
fn touching(component: &Component, offset: u32) -> impl Iterator<Item = &Token<TokenType>> {
    let tokens = &component.tokens;
    ([offset.checked_sub(1), Some(offset)].into_iter().flatten())
        .filter_map(|at| Some(tokens.get(tokens.at(at)?)))
}

/// The sigil and the word of the tag of a block, a clause or a special tag that `offset` touches.
fn tag_at(component: &Component, text: &str, offset: u32) -> Option<Span> {
    touching(component, offset).find_map(|token| {
        if !matches!(token.kind, TokenType::BlockOpen | TokenType::BlockKeyword) {
            return None;
        }
        let written = token.span.text(text);
        let sigil = written.find(['#', ':', '/', '@'])? as u32;
        let tag = Span::new(token.span.start_offset + sigil, token.span.end_offset);
        (tag.start_offset <= offset && offset <= tag.end_offset).then_some(tag)
    })
}

/// The sigil before the word that `offset` is in or at the end of, and that word.
fn word_at(component: &Component, text: &str, offset: u32) -> Option<(u8, Span)> {
    let tag = tag_at(component, text, offset)?;
    let word = Span::new(tag.start_offset + 1, tag.end_offset);
    (word.start_offset <= offset).then(|| (tag.text(text).as_bytes()[0], word))
}

/// The innermost block that starts before `offset` and holds it.
fn block_around(component: &Component, offset: u32) -> Option<Block> {
    (component.nodes.iter())
        .filter_map(|node| Some((node.span(), Block::of(node)?)))
        .filter(|(span, _)| span.start_offset < offset && offset < span.end_offset)
        .max_by_key(|(span, _)| span.start_offset)
        .map(|(_, block)| block)
}

/// What goes on from `sigil`, in place of `span`, the part of the word typed.
fn words(component: &Component, text: &str, sigil: u8, span: Span) -> Vec<Completion> {
    let item = |label: &str, new_text: String, documentation: &str| Completion {
        label: label.to_owned(),
        kind: Kind::Keyword,
        // The first of the list, and chosen.
        sort_text: Some("-1".to_owned()),
        preselect: true,
        filter_text: None,
        snippet: true,
        span,
        new_text,
        documentation: Some(markdown(documentation.to_owned())),
        suggest_again: false,
    };
    let around = || block_around(component, span.start_offset - 1);
    match sigil {
        b'#' => {
            let close = if closes_next(text, span.end_offset) {
                ""
            } else {
                "}"
            };
            (BLOCKS.iter())
                .map(|(block, label, body)| {
                    item(label, format!("{body}{close}"), block.documentation())
                })
                .collect()
        }
        b'@' => (TAGS.iter())
            .map(|(tag, documentation)| item(tag, (*tag).to_owned(), documentation))
            .collect(),
        b':' => {
            let Some(block) = around() else {
                return Vec::new();
            };
            let clauses: &[&str] = match block {
                Block::If => &["else", "else if"],
                Block::Each => &["else"],
                Block::Await => &["then", "catch"],
                Block::Key | Block::Snippet => &[],
            };
            (clauses.iter())
                .map(|clause| item(clause, (*clause).to_owned(), block.documentation()))
                .collect()
        }
        _ => around()
            .map(|block| item(block.name(), block.name().to_owned(), block.documentation()))
            .into_iter()
            .collect(),
    }
}

/// Whether the tag's `}` is the next thing after `offset`, past the rest of its word.
fn closes_next(text: &str, offset: u32) -> bool {
    text[offset as usize..]
        .trim_start_matches(|c: char| c.is_ascii_alphanumeric())
        .trim_start_matches(is_javascript_space)
        .starts_with('}')
}

/// The `on:` directive of an element and the modifier of it that `offset` is in or at the end of.
fn modifier_at<'c>(
    component: &'c Component,
    text: &str,
    offset: u32,
) -> Option<(&'c Attribute, Span)> {
    let holds = |span: Span| span.start_offset <= offset && offset <= span.end_offset;
    let attribute = (component.nodes.iter())
        .filter_map(|node| match node {
            TemplateNode::Element {
                name,
                attributes,
                start_tag,
                ..
            } if holds(*start_tag) && !names_component(name.text(text)) => Some(attributes),
            _ => None,
        })
        .flat_map(|attributes| attributes.get(&component.attributes))
        .find(|attribute| attribute.kind == AttributeKind::On && holds(attribute.name))?;
    let modifier = (attribute.modifiers.get(&component.modifiers).iter())
        .copied()
        .find(|&modifier| holds(modifier))?;
    Some((attribute, modifier))
}

fn names_component(tag: &str) -> bool {
    tag.starts_with(|c: char| c.is_uppercase()) || tag.contains('.')
}

/// The modifiers that go with those `attribute` has beside `typed`.
fn modifiers(
    component: &Component,
    text: &str,
    attribute: &Attribute,
    typed: Span,
    offset: u32,
) -> Vec<Completion> {
    let others: Vec<&str> = (attribute.modifiers.get(&component.modifiers).iter())
        .filter(|&&modifier| modifier != typed)
        .map(|modifier| modifier.text(text))
        .collect();
    (MODIFIERS.iter())
        .filter(|modifier| {
            !others.contains(&modifier.name)
                && !(modifier.conflicts.iter()).any(|conflict| others.contains(conflict))
        })
        .map(|modifier| Completion {
            label: modifier.name.to_owned(),
            kind: Kind::Event,
            sort_text: None,
            preselect: false,
            filter_text: None,
            snippet: false,
            span: Span::new(typed.start_offset, offset),
            new_text: modifier.name.to_owned(),
            documentation: Some(markdown(modifier.documentation())),
            suggest_again: false,
        })
        .collect()
}

/// The `@component` that starts a component's documentation, where a comment starts.
fn component_documentation(component: &Component, text: &str, offset: u32) -> Option<Completion> {
    const LABEL: &str = "@component";
    let comment = (component.nodes.iter()).find_map(|node| match node {
        // One that is not closed yet runs to the end, past the spaces the parser leaves out.
        TemplateNode::Comment { data, span }
            if data.start_offset <= offset
                && (offset <= data.end_offset || data.end_offset == span.end_offset) =>
        {
            Some(*data)
        }
        _ => None,
    })?;
    let before = Span::new(comment.start_offset, offset).text(text);
    let typed = before.trim_start_matches(is_javascript_space);
    if !LABEL.starts_with(typed) && !LABEL[1..].starts_with(typed) {
        return None;
    }
    Some(Completion {
        label: LABEL.to_owned(),
        kind: Kind::Snippet,
        sort_text: Some("-1".to_owned()),
        preselect: true,
        filter_text: None,
        snippet: true,
        span: Span::new(offset - typed.len() as u32, offset),
        new_text: format!("{LABEL}\n$1\n"),
        documentation: Some(Contents::Text(
            "Documentation for this component. It will show up on hover. You can use markdown and \
             code blocks here"
                .to_owned(),
        )),
        suggest_again: false,
    })
}

/// Whether `offset` of `text` is in the start tag of an element of `component` where an
/// attribute's name goes, past the tag's own and in no attribute.
#[must_use]
pub fn between_attributes(component: &Component, text: &str, offset: u32) -> bool {
    let Some(before) = text.get(..offset as usize) else {
        return false;
    };
    // A start tag left open ends before the whitespace after it.
    let read = before.trim_end_matches(is_ecmascript_whitespace).len() as u32;
    component.nodes.iter().any(|node| match node {
        TemplateNode::Element {
            name,
            start_tag,
            attributes,
            ..
        } => {
            name.end_offset < offset
                && (name.end_offset..=start_tag.end_offset).contains(&read)
                && !(component.attributes(*attributes).iter()).any(|attribute| {
                    attribute.span.start_offset < offset && offset < attribute.span.end_offset
                })
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests;
