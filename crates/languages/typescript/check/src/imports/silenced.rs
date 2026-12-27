//! The comment that silences the errors of a line, as TypeScript finds it.

use oxc_ast::Comment;
use rsvelte_kernel::source::positions::Span;

/// The directive that silences an error at `offset` of `source`, whose `comments` are in order: one
/// on the nearest line above that is neither blank nor only a line comment, or on a line between.
pub(super) fn by(comments: &[Comment], source: &str, offset: u32) -> Option<Span> {
    let line_start = |at: usize| source[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let mut below = line_start(offset as usize);
    while below > 0 {
        let end = below - 1;
        let start = line_start(end);
        let first = comments.partition_point(|comment| (comment.span.end as usize) <= start);
        let directive = (comments[first..].iter())
            .take_while(|comment| (comment.span.end as usize) <= end)
            .map(|comment| Span::new(comment.span.start.max(start as u32), comment.span.end))
            .find(|line| is_directive(line.text(source)));
        if directive.is_some() {
            return directive;
        }
        let line = source[start..end].trim();
        if !line.is_empty() && !line.starts_with("//") {
            return None;
        }
        below = start;
    }
    None
}

/// Whether the last line of a comment is a directive.
fn is_directive(line: &str) -> bool {
    let text = line
        .trim_start()
        .trim_start_matches(['/', '*'])
        .trim_start();
    ["@ts-ignore", "@ts-expect-error"]
        .iter()
        .any(|name| text.starts_with(name))
}

#[cfg(test)]
mod tests;
