//! The component as svelte-check's checker reads it, in a file and while a person types.

use super::reading::{Markup, Recording, Scripts};
use super::{ParseResult, parse_as, parse_with};
use crate::syntax_tree::Component;

/// The component as svelte-check's checker reads svelte2tsx's output.
///
/// Each script is TypeScript when [`Component::checked_as_typescript`], else JavaScript with
/// JSX, where TypeScript also reads TypeScript syntax and reports it.
///
/// The errors of a script that language rejects are [`Component::script_typescript_errors`],
/// and its program is empty.
///
/// # Errors
///
/// As [`super::parse`], outside the scripts.
pub fn parse_as_checked(source_text: &str) -> ParseResult<Component> {
    parse_scripts_as_checked(source_text, Markup::Compiler)
}

/// [`parse_as_checked`] while a tag is typed: its markup reads as [`super::parse_for_editor`] reads
/// it.
///
/// # Errors
///
/// As [`super::parse_for_editor`].
pub fn parse_for_editor_as_checked(source_text: &str) -> ParseResult<Component> {
    parse_scripts_as_checked(source_text, Markup::Editor)
}

fn parse_scripts_as_checked(source_text: &str, markup: Markup) -> ParseResult<Component> {
    let component = parse_with(
        source_text,
        Scripts::ReadAsChecked,
        markup,
        Recording::Words,
    )?;
    // The compiler's language came first; svelte2tsx's can differ only by the script tags.
    let read_as = |component: &Component| {
        [&component.instance, &component.module]
            .into_iter()
            .flatten()
            .any(|script| script.typescript)
    };
    let typescript = component.checked_as_typescript(source_text);
    if read_as(&component) == typescript {
        return Ok(component);
    }
    Ok(parse_as(
        source_text,
        Scripts::ReadAsChecked,
        markup,
        Recording::Words,
        typescript,
    )
    .0?)
}
