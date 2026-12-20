//! Where an editor folds a component's style sheet, as the official server's CSS part folds it.
//!
//! Each block and comment over more than one line folds, and so does each `/* #region */` up to
//! its `/* #endregion */`, for an editor that folds whole lines.

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::syntax_tree::{Rule, RuleKind};

use crate::folding::{FoldingKind, FoldingRange};
use crate::is_javascript_space;

/// The identifier of the task that writes the folding ranges of each component's style sheet.
pub const TASK: &str = "svelte.css-folding/default";

#[derive(Debug)]
pub(crate) struct StylesheetFolding;

impl Task for StylesheetFolding {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        let component = match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        match super::of(component, text) {
            Ok(sheet) => {
                let ranges = sheet.map_or_else(Vec::new, |sheet| folding_ranges(sheet, text));
                out.file("folding.json", crate::folding::json(&ranges));
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// The ranges sorted by their lines, without one that crosses the range before it.
#[must_use]
pub fn folding_ranges(sheet: &StyleSheet, text: &str) -> Vec<FoldingRange> {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let line = |byte: u32| lines.line_column(byte).line - 1;
    // Each range with the offset of the token that ends it, as the server's scanner meets them.
    let mut found: Vec<(u32, FoldingRange)> = Vec::new();
    blocks(&sheet.rules, sheet, &line, &mut found);
    let mut regions = Vec::new();
    for &comment in &sheet.comments {
        let (start_line, end_line) = (line(comment.start_offset), line(comment.end_offset));
        let range = match region_marker(comment.text(text)) {
            Some(Marker::Start) => {
                regions.push(start_line);
                None
            }
            Some(Marker::End) => regions.pop().map(|start_line| FoldingRange {
                start_line,
                end_line,
                kind: Some(FoldingKind::Region),
            }),
            None => Some(FoldingRange {
                start_line,
                end_line,
                kind: Some(FoldingKind::Comment),
            }),
        };
        if let Some(range) = range.filter(|range| range.start_line != range.end_line) {
            found.push((comment.start_offset, range));
        }
    }
    found.sort_by_key(|&(at, _)| at);
    let mut ranges: Vec<FoldingRange> = found.into_iter().map(|(_, range)| range).collect();
    ranges.sort_by_key(|range| (range.start_line, range.end_line));
    let mut previous_end = None;
    ranges.retain(|range| {
        let crosses =
            previous_end.is_some_and(|end| range.start_line < end && end < range.end_line);
        if !crosses {
            previous_end = Some(range.end_line);
        }
        !crosses
    });
    ranges
}

/// A range from each block's `{` to the line before its `}`, or to the `}` where the block's
/// last token shares its line.
fn blocks(
    rules: &[Rule],
    sheet: &StyleSheet,
    line: &impl Fn(u32) -> u32,
    found: &mut Vec<(u32, FoldingRange)>,
) {
    for rule in rules {
        blocks(&rule.children, sheet, line, found);
        let block = match rule.kind {
            RuleKind::Style { block, .. }
            | RuleKind::Keyframe { block, .. }
            | RuleKind::At {
                block: Some(block), ..
            } => block,
            RuleKind::At { block: None, .. } => continue,
        };
        let close = block.end_offset - 1;
        let last = last_token_end(rule, sheet, block);
        let mut end_line = line(close);
        if line(last) != end_line {
            end_line -= 1;
        }
        let start_line = line(block.start_offset);
        if start_line != end_line {
            found.push((
                close,
                FoldingRange {
                    start_line,
                    end_line,
                    kind: None,
                },
            ));
        }
    }
}

/// Where the last token before the `}` of `block` ends: a declaration, a rule, a comment or the
/// `{`.
fn last_token_end(rule: &Rule, sheet: &StyleSheet, block: Span) -> u32 {
    let close = block.end_offset - 1;
    let declaration = rule.declarations.last().map(|d| d.span.end_offset);
    let child = rule.children.last().map(|r| r.span.end_offset);
    let comments = &sheet.comments;
    let before = comments.partition_point(|c| c.end_offset <= close);
    let comment = (before.checked_sub(1))
        .map(|index| comments[index].end_offset)
        .filter(|&end| end > block.start_offset);
    [declaration, child, comment]
        .into_iter()
        .flatten()
        .fold(block.start_offset + 1, u32::max)
}

enum Marker {
    Start,
    End,
}

/// What the server's `/^\s*\/\*\s*(#region|#endregion)\b\s*(.*?)\s*\*\//` finds in a comment.
fn region_marker(comment: &str) -> Option<Marker> {
    let inner = comment.strip_prefix("/*")?.strip_suffix("*/")?;
    let inner = inner.trim_start_matches(is_javascript_space);
    let (marker, rest) = if let Some(rest) = inner.strip_prefix("#endregion") {
        (Marker::End, rest)
    } else {
        (Marker::Start, inner.strip_prefix("#region")?)
    };
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if rest.starts_with(word) {
        return None;
    }
    // `.` matches no line terminator.
    let terminator = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let middle = rest.trim_matches(is_javascript_space);
    (!middle.contains(terminator)).then_some(marker)
}
