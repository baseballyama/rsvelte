//! The ranges an editor grows a selection through in a component's style sheet, as the official
//! Svelte language server's CSS part gives them.
//!
//! Each node around the cursor counts from the innermost out, once for each span, with the inside
//! of a block's braces before the block.

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_syntax::StyleSheet;

use super::nodes::{Kind, NodeId, Nodes, ROOT};

/// The identifier of the task that writes the ranges at the places the oracle asks at.
pub const TASK: &str = "svelte.css-selection/default";

/// The ranges around byte `offset` of `text`, from the innermost out, in the style sheet `sheet`;
/// `None` outside it.
#[must_use]
pub fn ranges(sheet: &StyleSheet, text: &str, offset: u32) -> Option<Vec<Span>> {
    let content = sheet.content;
    if offset < content.start_offset || offset > content.end_offset {
        return None;
    }
    Some(around(&Nodes::new(sheet, text), content, offset))
}

fn around(nodes: &Nodes, content: Span, offset: u32) -> Vec<Span> {
    // The server places a list it places nowhere at the start of the sheet.
    let span = |id: NodeId| {
        (nodes.get(id).span)
            .unwrap_or_else(|| Span::new(content.start_offset, content.start_offset))
    };
    let mut found = Vec::new();
    let mut at = nodes.child_at(ROOT, offset, true);
    while let Some(id) = at {
        let node = nodes.get(id);
        at = node.parent;
        if let Some(parent) = node.parent
            && nodes.start(id) == nodes.start(parent)
            && nodes.end(id) == nodes.end(parent)
        {
            continue;
        }
        let whole = span(id);
        if node.kind == Kind::Declarations
            && whole.start_offset < offset
            && offset < whole.end_offset
        {
            found.push(Span::new(whole.start_offset + 1, whole.end_offset - 1));
        }
        found.push(whole);
    }
    if found.is_empty() {
        found.push(Span::new(offset, offset));
    }
    found
}

pub(crate) struct StylesheetSelections;

impl Task for StylesheetSelections {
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
                let listed = sheet.map_or_else(String::new, |sheet| listed(sheet, text));
                out.file("selection.txt", listed);
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// The ranges at each place the oracle asks at, a line each: where it was asked, then each range
/// from the innermost out.
fn listed(sheet: &StyleSheet, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let nodes = Nodes::new(sheet, text);
    let mut out = String::new();
    for offset in super::places::places(sheet, text, true) {
        out.push_str(&at(offset));
        for span in around(&nodes, sheet.content, offset) {
            out.push(' ');
            out.push_str(&at(span.start_offset));
            out.push('-');
            out.push_str(&at(span.end_offset));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
