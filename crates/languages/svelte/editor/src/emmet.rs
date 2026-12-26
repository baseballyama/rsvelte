//! The Emmet abbreviations an editor expands in a component's text, as the official Svelte language
//! server's HTML part does.

use std::fmt::Write as _;

use rsvelte_emmet::Completion;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_markup_emmet::settings::Settings;
use rsvelte_markup_emmet::{Random, complete};
use rsvelte_svelte_syntax::syntax_tree::Component;
use sha2::{Digest, Sha256};

use crate::completion::position;
use crate::markup::Markup;

/// The identifier of the task that writes the expansions at the ends of the words of a text.
pub const TASK: &str = "svelte.emmet/default";

/// What Emmet offers at byte `offset` of `text`, whose markup `markup` reads, each with the text it
/// replaces.
///
/// The official server reads the abbreviation back to the start of the line, and so replaces a
/// `{#if x}` before it too; here it starts in the text the cursor is in.
#[must_use]
pub fn expansions(
    markup: &Markup,
    text: &str,
    offset: u32,
    settings: &Settings,
    random: &mut Random,
) -> Vec<(Span, Completion)> {
    let Some(found) = markup.text_at(offset, text) else {
        return Vec::new();
    };
    let written = found.text(text);
    let cursor = (offset - found.start_offset) as usize;
    let start = written[..cursor].rfind(['\n', '\r']).map_or(0, |at| at + 1);
    let end = (written[cursor..].find(['\n', '\r'])).map_or(written.len(), |at| cursor + at);
    let line_start = found.start_offset + start as u32;
    complete(&written[start..end], cursor - start, settings, random)
        .into_iter()
        .map(|item| {
            let start = line_start + item.replaced.start as u32;
            let end = line_start + item.replaced.end as u32;
            (Span::new(start, end), item)
        })
        .collect()
}

#[derive(Debug)]
pub(crate) struct Expansions;

impl Task for Expansions {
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
                out.file("emmet.txt", listed(component, context.source_text()));
            }
            Err(error) => out.diagnostics.push(error.clone()),
        }
    }
}

/// How many words the texts have, then a line for each one Emmet offers something at the end of:
/// where it ends, how many items there are and the sha256 of the items, as the oracle writes them.
/// A word right after a tag or an expression is left out: there the official server replaces that
/// markup too, which [`expansions`] does not.
fn listed(component: &Component, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let markup = Markup::new(component, text);
    let settings = Settings {
        suggest_snippets: true,
        ..Settings::default()
    };
    let mut words = 0;
    let mut out = String::new();
    for span in markup.texts() {
        let written = span.text(text);
        for word in written.split_ascii_whitespace() {
            let start = span.start_offset as usize + word.as_ptr().addr() - written.as_ptr().addr();
            if start > 0 && !text.as_bytes()[start - 1].is_ascii_whitespace() {
                continue;
            }
            words += 1;
            let offset = (start + word.len()) as u32;
            let items = expansions(&markup, text, offset, &settings, &mut Random::new(1));
            if !items.is_empty() {
                // Writing to a `String` cannot fail.
                _ = writeln!(
                    out,
                    "{} {}",
                    position(&lines, offset),
                    described(&lines, &items)
                );
            }
        }
    }
    format!("{words} words\n{out}")
}

/// How many `items` there are, and the sha256 of the items' fields.
pub(crate) fn described(lines: &LineIndex, items: &[(Span, Completion)]) -> String {
    let mut hash = Sha256::new();
    for (index, (span, item)) in items.iter().enumerate() {
        if index > 0 {
            hash.update("\u{2}");
        }
        let range = format!(
            "{}-{}",
            position(lines, span.start_offset),
            position(lines, span.end_offset)
        );
        let fields = [
            item.label.as_str(),
            &range,
            item.sort_text.as_deref().unwrap_or_default(),
            item.filter_text.as_deref().unwrap_or_default(),
            &item.snippet,
            &item.documentation,
        ];
        hash.update(fields.join("\u{1}"));
    }
    let mut out = format!("{} ", items.len());
    for byte in &hash.finalize()[..8] {
        _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests;
