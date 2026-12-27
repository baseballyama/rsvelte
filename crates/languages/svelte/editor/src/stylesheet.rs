//! What an editor shows of a component's style sheet, as the official Svelte language server's CSS
//! part shows it.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_emmet::settings::Language;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::language_service::scanner::Dialect;
use rsvelte_svelte_syntax::syntax_tree::{Component, Style};

pub mod colors;
pub mod completion;
pub mod emmet;
mod facts;
pub mod folding;
pub mod highlight;
pub mod hover;
mod lint;
mod nodes;
mod places;
mod reading;
pub mod selection;
pub mod symbols;

/// What svelte-check reports in the component's style sheet.
///
/// That is the language service's parse errors, then its lint warnings: nothing in a language it
/// does not validate, SCSS and Less with their own parsers, and every other language as CSS.
#[must_use]
pub fn diagnostics(component: &Component, text: &str) -> Vec<Diagnostic> {
    let Some(style) = &component.style else {
        return Vec::new();
    };
    let language = language(style, text);
    let dialect = match language.strip_prefix("text/").unwrap_or(language) {
        "postcss" | "sass" | "stylus" | "styl" => return Vec::new(),
        "scss" => Dialect::Scss,
        "less" => Dialect::Less,
        _ => Dialect::Standard,
    };
    let tree = rsvelte_stylesheet_syntax::language_service::parse(text, style.content, dialect);
    let errors = (tree.parse_errors().into_iter())
        .map(|marker| Diagnostic::error(marker.error.id(), marker.error.message(), marker.span));
    let nodes = nodes::Nodes::from_tree(&tree);
    errors.chain(lint::lint(&nodes, text)).collect()
}

/// The language the server reads `style` in: the first non-empty of `lang` and `type`.
fn language<'t>(style: &Style, text: &'t str) -> &'t str {
    let value = |wanted: &str| {
        (style.attributes.iter())
            .find(|(name, _)| name.text(text) == wanted)
            .and_then(|(_, value)| value.map(|value| value.text(text)))
            .filter(|value| !value.is_empty())
    };
    value("lang").or_else(|| value("type")).unwrap_or("css")
}

/// The text of a component's style sheet, with the language the server completes it in.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub content: Span,
    pub language: Language,
}

impl Source {
    /// `None` without a `<style>`, or with one in Stylus, which the server does not complete.
    #[must_use]
    pub fn of(component: &Component, text: &str) -> Option<Self> {
        let style = component.style.as_ref()?;
        let language = language(style, text);
        let language = match language.strip_prefix("text/").unwrap_or(language) {
            "stylus" | "styl" => return None,
            "scss" => Language::Scss,
            "less" => Language::Less,
            "sass" => Language::Indented,
            _ => Language::Standard,
        };
        Some(Self {
            content: style.content,
            language,
        })
    }
}

/// The style sheet the server reads as CSS; `Ok(None)` without a `<style>`.
///
/// # Errors
///
/// When the server reads the sheet in another language, or the sheet does not parse.
pub fn of<'c>(component: &'c Component, text: &str) -> Result<Option<&'c StyleSheet>, Diagnostic> {
    let Some(style) = &component.style else {
        return Ok(None);
    };
    let language = language(style, text);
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

#[cfg(test)]
mod tests;
