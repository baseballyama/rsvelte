//! What an editor highlights in a component's markup beside the cursor: the names of an element's
//! tags, and the keywords of a Svelte block, as the official Svelte language server does.

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{Component, TokenType};

use crate::completion::is_component;
use crate::markup::Markup;

/// The name in the start tag of the element whose tag names `offset`, and the one in its end tag.
/// `None` on a component, whose name is the type checker's.
#[must_use]
pub fn tag_names(markup: &Markup, text: &str, offset: u32) -> Option<(Span, Option<Span>)> {
    let element = markup.at(offset)?;
    let end = element.end_tag.map(|(_, name)| name);
    let named = holds(element.name, offset) || end.is_some_and(|end| holds(end, offset));
    (named && !element.name.is_empty() && !is_component(element.name.text(text)))
        .then_some((element.name, end))
}

/// The keywords of the block that has one at `offset`, such as `#if`, `:else` and `/if`, or the
/// one of a tag such as `{@html}`.
#[must_use]
pub fn keywords(component: &Component, text: &str, offset: u32) -> Option<Vec<Span>> {
    let mut open: Vec<Vec<Span>> = Vec::new();
    for token in component.tokens.iter() {
        let word = token.span.text(text);
        match token.kind {
            TokenType::BlockOpen => {
                let word = word.trim_start_matches('{');
                let start = token.span.end_offset - word.len() as u32;
                let span = Span::new(start, token.span.end_offset);
                if word.starts_with('#') {
                    open.push(vec![span]);
                } else if word.starts_with('@') {
                    if holds(span, offset) {
                        return Some(vec![span]);
                    }
                } else if let Some(block) = open.last_mut() {
                    block.push(span);
                    if word.starts_with('/') {
                        let block = open.pop()?;
                        if block.iter().any(|keyword| holds(*keyword, offset)) {
                            return Some(block);
                        }
                    }
                }
            }
            // `if` of `{:else if`, and `then` or `catch` of `{#await promise then value}`.
            TokenType::BlockKeyword => match (word, open.last_mut()) {
                ("if", Some(block)) => {
                    if let Some(last) = block.last_mut() {
                        last.end_offset = token.span.end_offset;
                    }
                }
                ("then" | "catch", Some(block)) => block.push(token.span),
                _ => {}
            },
            _ => {}
        }
    }
    None
}

const fn holds(span: Span, offset: u32) -> bool {
    span.start_offset <= offset && offset <= span.end_offset
}

#[cfg(test)]
mod tests;
