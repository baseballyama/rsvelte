//! The folds of Svelte's blocks: each branch, from the tag that opens it up to the line before the
//! tag that ends it.

use rsvelte_kernel::source::positions::LineIndex;
use rsvelte_svelte_syntax::syntax_tree::{Component, TokenType};

use super::{FoldingRange, line};

pub(super) fn folds(component: &Component, text: &str, lines: &LineIndex) -> Vec<FoldingRange> {
    let mut ranges = Vec::new();
    // Where the tag that opens the branch of each open block ends.
    let mut open: Vec<u32> = Vec::new();
    let mut in_opening_tag = false;
    for token in component.tokens.iter() {
        match token.kind {
            TokenType::BlockOpen => {
                // The `{` is a token of its own where a space follows it.
                let tag = token.span.text(text).trim_start_matches('{');
                let ends = tag.starts_with([':', '/']);
                if ends && let Some(start) = open.pop() {
                    let start_line = line(lines, start);
                    let end_line = line(lines, token.span.start_offset).saturating_sub(1);
                    if start_line < end_line {
                        ranges.push(FoldingRange {
                            start_line,
                            end_line,
                            kind: None,
                        });
                    }
                }
                in_opening_tag = tag.starts_with([':', '#']);
            }
            TokenType::MustacheClose if in_opening_tag => {
                in_opening_tag = false;
                open.push(token.span.start_offset);
            }
            _ => {}
        }
    }
    ranges
}
