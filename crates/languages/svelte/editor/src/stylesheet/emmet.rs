//! The Emmet abbreviations an editor expands in a component's style sheet, as the official Svelte
//! language server's CSS part does.

use std::fmt::Write as _;

use rsvelte_emmet::Completion as Expansion;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_emmet::settings::Settings;
use rsvelte_stylesheet_emmet::{Place, complete};
use rsvelte_stylesheet_syntax::StyleSheet;

use super::Source;
use super::completion::{Completion, read};
use super::places::places;
use crate::completion::position;
use crate::emmet::described;

/// The identifier of the task that writes the expansions at the places the oracle asks at.
pub const TASK: &str = "svelte.css-emmet/default";

/// What Emmet offers at byte `offset` of `text`, in the style sheet `source`, each with the text it
/// replaces. The `place` is what [`super::completion::completions`] finds at the offset.
#[must_use]
pub fn expansions(
    source: Source,
    text: &str,
    offset: u32,
    place: Place,
    settings: &Settings,
) -> Vec<(Span, Expansion)> {
    let content = source.content;
    let before = &text[content.start_offset as usize..offset as usize];
    let line = before
        .rfind(['\n', '\r'])
        .map_or(before, |at| &before[at + 1..]);
    let line_start = offset - line.len() as u32;
    complete(line, line.len(), place, settings)
        .into_iter()
        .map(|item| {
            let start = line_start + item.replaced.start as u32;
            let end = line_start + item.replaced.end as u32;
            (Span::new(start, end), item)
        })
        .collect()
}

#[derive(Debug)]
pub(crate) struct StylesheetExpansions;

impl Task for StylesheetExpansions {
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
        let component = match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        match super::of(component, text) {
            Ok(sheet) => {
                let listed = (sheet.zip(Source::of(component, text)))
                    .and_then(|(sheet, source)| listed(sheet, source, text));
                out.file("emmet.txt", listed.unwrap_or_default());
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// A line for each place Emmet offers something at, as [`described`] writes it.
fn listed(sheet: &StyleSheet, source: Source, text: &str) -> Option<String> {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let nodes = read(source, text)?;
    let settings = Settings::new(source.language);
    let mut out = String::new();
    for offset in places(sheet, text, false) {
        let found = Completion::new(&nodes, text, source.content.start_offset, offset, true).run();
        let items = (found.place).map_or_else(Vec::new, |place| {
            expansions(source, text, offset, place, &settings)
        });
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
    Some(out)
}

#[cfg(test)]
mod tests;
