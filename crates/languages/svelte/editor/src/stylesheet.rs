//! What an editor shows of a component's style sheet, as the official Svelte language server's CSS
//! part shows it.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_svelte_syntax::syntax_tree::Component;

pub mod folding;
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

#[cfg(test)]
mod tests;
