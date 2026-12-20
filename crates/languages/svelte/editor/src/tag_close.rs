//! The end tag an editor writes after a start tag's `>` or an end tag's `</`, as the official
//! Svelte language server's HTML part completes it.

use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};
use rsvelte_svelte_syntax::markup_scanner::{Scanner, State, Token, matching_braces};

use crate::markup::{Element, Markup};

pub const TASK: &str = "svelte.tag-close/default";

/// What the editor inserts at `offset`, as a snippet: after a start tag's `>`, its end tag behind
/// the cursor, and after `</`, the name of the element still open with its `>`.
#[must_use]
pub fn completion(markup: &Markup, text: &str, offset: u32) -> Option<String> {
    let before = text.get(..offset as usize)?.chars().next_back()?;
    if !matches!(before, '>' | '/') {
        return None;
    }
    let start = markup
        .at(offset)
        .map_or(0, |element| element.span.start_offset);
    if inside_braces(text, start as usize, offset as usize) {
        return None;
    }
    let path = markup.before(offset);
    if before == '>' {
        let element = path.last()?;
        let open = element.end_tag.is_none_or(|(start, _)| start > offset);
        let name = element.name.text(text);
        let void = rsvelte_markup_syntax::elements::is_void(&name.to_ascii_lowercase());
        if element.span.start_offset >= offset || !open || void {
            return None;
        }
        return scanned(text, element, offset, Token::StartTagClose)
            .then(|| format!("$0</{name}>"));
    }
    // The innermost element its own end tag or `/>` has not closed before the cursor.
    let element = (path.iter().rev()).find(|element| {
        !element.closed || element.end_tag.is_some_and(|(start, _)| start > offset)
    })?;
    let name = element.name.text(text);
    let closed = text.as_bytes().get(offset as usize) == Some(&b'>');
    scanned(text, element, offset, Token::EndTagOpen).then(|| {
        let mut snippet = name.to_owned();
        if !closed {
            snippet.push('>');
        }
        snippet
    })
}

/// Whether scanning plain HTML from `element`'s start finds `token` ending at `offset`.
fn scanned(text: &str, element: &Element, offset: u32, token: Token) -> bool {
    let offset = offset as usize;
    let start = element.span.start_offset as usize;
    let mut scanner = Scanner::new(text, start, State::WithinContent, false);
    loop {
        let next = scanner.scan();
        if next == Token::Eos || scanner.position > offset {
            return false;
        }
        if next == token && scanner.position == offset {
            return true;
        }
    }
}

/// The language server's `isInsideMoustacheTag`: whether `offset` is inside a `{…}`, or past one
/// that never closes, scanning from the first `{` at or after `start`.
fn inside_braces(text: &str, start: usize, offset: usize) -> bool {
    // Without a `{` there, JavaScript's `indexOf` gives -1 and the scan starts at the text's start.
    let mut index = match text.get(start..).and_then(|rest| rest.find('{')) {
        Some(first) if start + first > offset => return false,
        Some(first) => start + first,
        None => 0,
    };
    while index < offset {
        if text.as_bytes()[index] != b'{' {
            index += 1;
            continue;
        }
        let (end, terminated) = matching_braces(text, index);
        if !terminated {
            return true;
        }
        index = end;
    }
    index > offset
}

pub(crate) struct TagClose;

impl Task for TagClose {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => {
                let text = context.source_text();
                out.file("tag-close.txt", listed(&Markup::new(component, text), text));
            }
            Err(error) => out.diagnostics.push(error.clone()),
        }
    }
}

/// A line for each place after a `>` or `/` with an answer: where, then the snippet.
fn listed(markup: &Markup, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let mut out = String::new();
    for (at, c) in text.char_indices() {
        if !matches!(c, '>' | '/') {
            continue;
        }
        let offset = (at + 1) as u32;
        if let Some(snippet) = completion(markup, text, offset) {
            let place = lines.line_column(offset);
            _ = writeln!(out, "{}:{} {snippet}", place.line - 1, place.column);
        }
    }
    out
}

#[cfg(test)]
mod tests;
