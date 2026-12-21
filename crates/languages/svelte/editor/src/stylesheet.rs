//! What an editor shows of a component's style sheet, as the official Svelte language server's CSS
//! part shows it.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_svelte_syntax::syntax_tree::Component;

pub mod colors;
pub mod completion;
mod facts;
pub mod folding;
pub mod highlight;
pub mod hover;
pub mod lint;
mod nodes;
mod places;
mod reading;
pub mod selection;
pub mod symbols;

/// The style sheet the server reads as CSS; `Ok(None)` without a `<style>`.
///
/// # Errors
///
/// When the server reads the sheet in another language, or the sheet does not parse.
pub fn of<'c>(component: &'c Component, text: &str) -> Result<Option<&'c StyleSheet>, Diagnostic> {
    let Some(style) = &component.style else {
        return Ok(None);
    };
    // The server's language is the first non-empty of `lang` and `type`, without `text/`.
    let value = |wanted: &str| {
        (style.attributes.iter())
            .find(|(name, _)| name.text(text) == wanted)
            .and_then(|(_, value)| value.map(|value| value.text(text)))
            .filter(|value| !value.is_empty())
    };
    let language = value("lang").or_else(|| value("type")).unwrap_or("css");
    if language.strip_prefix("text/").unwrap_or(language) != "css" {
        return Err(Diagnostic::error(
            "style_language_unsupported",
            format!("rsvelte reads no style sheet in {language}"),
            style.span,
        ));
    }
    style.sheet.as_ref().map(Some).map_err(Clone::clone)
}

/// `span` from its first token that is not a comment, where the server's node starts.
fn without_leading_comments(span: Span, sheet: &StyleSheet) -> Span {
    let mut start = span.start_offset;
    let first = sheet.comments.partition_point(|c| c.start_offset < start);
    for comment in &sheet.comments[first..] {
        if comment.start_offset != start || comment.end_offset > span.end_offset {
            break;
        }
        start = comment.end_offset;
        // The whitespace after the comment.
        if let Ok(space) = sheet
            .whitespace
            .binary_search_by_key(&start, |w| w.start_offset)
        {
            start = sheet.whitespace[space].end_offset.min(span.end_offset);
        }
    }
    Span::new(start, span.end_offset)
}

/// `span` to the end of its last token that is not a comment, where the server's node ends.
fn without_trailing_comments(span: Span, sheet: &StyleSheet) -> Span {
    let mut end = span.end_offset;
    let last = sheet.comments.partition_point(|c| c.end_offset <= end);
    for comment in sheet.comments[..last].iter().rev() {
        if comment.end_offset != end || comment.start_offset < span.start_offset {
            break;
        }
        end = comment.start_offset;
        // The whitespace before the comment.
        if let Ok(space) = sheet
            .whitespace
            .binary_search_by_key(&end, |w| w.end_offset)
        {
            end = sheet.whitespace[space].start_offset.max(span.start_offset);
        }
    }
    Span::new(span.start_offset, end)
}

#[cfg(test)]
mod tests;
