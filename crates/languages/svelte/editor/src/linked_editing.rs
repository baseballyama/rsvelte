//! The tag names an editor renames together: an element's start and end tag, as the official Svelte
//! language server's HTML part links them.

use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};

use crate::markup::Markup;

pub const TASK: &str = "svelte.linked-editing/default";

/// The words an editor types into linked ranges: the official server leaves out `.`, so that a
/// component's tag such as `Foo.Bar` is renamed as a whole.
pub const WORD_PATTERN: &str =
    r#"(-?\d*\.\d\w*)|([^\`\~\!\@\#\^\&\*\(\)\=\+\[\{\]\}\\\|\;\:\'\"\,\<\>\/\s]+)"#;

/// The names of the start and end tag of the element whose name holds `offset`, in either tag.
#[must_use]
pub fn ranges(markup: &Markup, text: &str, offset: u32) -> Option<[Span; 2]> {
    let element = markup.at(offset)?;
    let (end_tag, _) = element.end_tag?;
    // Both ranges are as long as the start tag's name, in the server's UTF-16 units.
    let length = element.name.text(text).encode_utf16().count();
    let open = after(text, element.span.start_offset + 1, length);
    let close = after(text, end_tag + 2, length);
    let holds = |span: Span| span.start_offset <= offset && offset <= span.end_offset;
    (holds(open) || holds(close)).then_some([open, close])
}

/// The span from `start` over `length` UTF-16 units of `text`, or to its end.
fn after(text: &str, start: u32, length: usize) -> Span {
    let mut units = 0;
    let mut end = start as usize;
    for c in text.get(end..).unwrap_or_default().chars() {
        if units >= length {
            break;
        }
        units += c.len_utf16();
        end += c.len_utf8();
    }
    Span::new(start, end as u32)
}

pub(crate) struct LinkedEditing;

impl Task for LinkedEditing {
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
                out.file(
                    "linked-editing.txt",
                    listed(&Markup::new(component, text), text),
                );
            }
            Err(error) => out.diagnostics.push(error.clone()),
        }
    }
}

/// A line for each run of places with the same ranges: its first and last place, then the ranges.
fn listed(markup: &Markup, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let mut out = String::new();
    let mut run: Option<(u32, u32, [Span; 2])> = None;
    let mut flush = |run: Option<(u32, u32, [Span; 2])>| {
        if let Some((first, last, [open, close])) = run {
            _ = writeln!(
                out,
                "{} {} {}-{} {}-{}",
                at(first),
                at(last),
                at(open.start_offset),
                at(open.end_offset),
                at(close.start_offset),
                at(close.end_offset),
            );
        }
    };
    let offsets = (text.char_indices().map(|(at, _)| at as u32)).chain([text.len() as u32]);
    for offset in offsets {
        let found = ranges(markup, text, offset);
        match (&mut run, found) {
            (Some((_, last, same)), Some(found)) if *same == found => *last = offset,
            (_, found) => {
                flush(run.take());
                run = found.map(|found| (offset, offset, found));
            }
        }
    }
    flush(run);
    out
}

#[cfg(test)]
mod tests;
