//! The corpus task of the completions.

use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};
use rsvelte_stylesheet_syntax::StyleSheet;
use sha2::{Digest, Sha256};

use super::{Completion, Documentation, read};
use crate::stylesheet::{self, Source, places};

/// The identifier of the task that writes the completions at the places the oracle asks at.
const TASK: &str = "svelte.css-completion/default";

#[derive(Debug)]
pub(crate) struct StylesheetCompletions;

impl Task for StylesheetCompletions {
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
        match stylesheet::of(component, text) {
            Ok(sheet) => {
                let source = Source::of(component, text);
                let listed =
                    (sheet.zip(source)).and_then(|(sheet, source)| listed(sheet, source, text));
                out.file("completion.txt", listed.unwrap_or_default());
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// The completions at each place the oracle asks at, a line each: where it was asked, how many
/// items, `0` for a complete list, and the sha256 of the items as the oracle writes them.
fn listed(sheet: &StyleSheet, source: Source, text: &str) -> Option<String> {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let nodes = read(source, text)?;
    let mut out = String::new();
    for offset in places::places(sheet, text, true) {
        let items = Completion::new(&nodes, text, sheet.content.start_offset, offset, true)
            .run()
            .items;
        let fields: Vec<String> = (items.iter())
            .map(|item| {
                let (range, new_text) = &item.edit;
                let documentation = match &item.documentation {
                    Some(Documentation::Markup { markdown, value }) => {
                        let kind = if *markdown { "markdown" } else { "plaintext" };
                        format!("{kind}:{value}")
                    }
                    Some(Documentation::Text(value)) => format!("text:{value}"),
                    None => String::new(),
                };
                [
                    item.label.clone(),
                    item.kind.number().to_string(),
                    item.sort_text.clone().unwrap_or_default(),
                    String::new(),
                    String::new(),
                    if item.snippet { "2" } else { "" }.to_owned(),
                    format!("{}-{}", at(range.start_offset), at(range.end_offset)),
                    new_text.clone(),
                    documentation,
                    if item.retrigger {
                        "editor.action.triggerSuggest"
                    } else {
                        ""
                    }
                    .to_owned(),
                    item.detail.clone().unwrap_or_default(),
                    if item.deprecated { "1" } else { "" }.to_owned(),
                ]
                .join("\u{1}")
            })
            .collect();
        // Writing to a `String` cannot fail.
        _ = write!(out, "{} {} 0 ", at(offset), items.len());
        for byte in &Sha256::digest(fields.join("\u{2}").as_bytes())[..8] {
            _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    Some(out)
}
