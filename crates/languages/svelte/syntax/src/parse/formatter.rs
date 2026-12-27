use super::reading::{Markup, Recording, Scripts};
use super::{ParseResult, parse_with};
use crate::syntax_tree::Component;

/// The component as [`super::parse_reading_scripts_as_typescript`] reads it, with fewer tokens.
///
/// The formatter reads tokens only around the JavaScript comments in the template and in tags,
/// so a component without them has no tokens. Otherwise each text is one token, since the
/// formatter reads no word of it, and so is each script, since the formatter reads a script's
/// tokens and comments from its program.
///
/// Where acorn would stop in a script is not recorded, as Prettier's Svelte plugin never gives a
/// script to acorn.
///
/// # Errors
///
/// As [`super::parse_reading_scripts_as_typescript`].
pub fn parse_for_formatter(source_text: &str) -> ParseResult<Component> {
    let read = |recording| {
        parse_with(
            source_text,
            Scripts::ReadAsPrettier,
            Markup::Compiler,
            recording,
        )
    };
    let component = read(Recording::None)?;
    // Few templates have a comment, so reading such a component twice costs less than recording
    // tokens in every component.
    if component.javascript.comments().is_empty() && component.tag_comments.is_empty() {
        return Ok(component);
    }
    // The second reading then takes the first one's arena.
    drop(component);
    Ok(read(Recording::Whole)?)
}
