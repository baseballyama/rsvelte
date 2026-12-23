use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::document::Document;

use crate::parse::ParseError;
use crate::syntax_tree::Component;

#[cfg(test)]
mod tests;

#[must_use]
pub fn matches(document: &Document) -> bool {
    document.path.ends_with(".svelte")
}

#[derive(Debug)]
pub struct Parsed;

impl Artifact for Parsed {
    type Output = Result<Component, ParseError>;

    const NAME: &'static str = "svelte.parse";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        crate::parse::parse(context.source_text())
    }
}

/// The component when every part of it parsed, its style sheet included.
///
/// The compiler and the type checker read this. Lint reads [`Parsed`] and tolerates a style
/// sheet's error, as `svelte-eslint-parser` does; the formatter reads
/// [`parsed_reading_scripts_as_typescript`].
///
/// # Errors
///
/// The parse error, or the style sheet's.
pub fn fully_parsed<'a>(context: &'a DocumentContext<'_>) -> Result<&'a Component, &'a Diagnostic> {
    let component = context.get::<Parsed>().as_ref()?;
    component.style_error().map_or(Ok(component), Err)
}

/// The component as [`crate::parse::parse_reading_scripts_as_typescript`] reads it, for a
/// document [`Parsed`] rejects.
#[derive(Debug)]
pub struct ParsedAsTypeScript;

impl Artifact for ParsedAsTypeScript {
    type Output = Result<Component, Diagnostic>;

    const NAME: &'static str = "svelte.parse.typescript";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        crate::parse::parse_reading_scripts_as_typescript(context.source_text()).map_err(Into::into)
    }
}

/// The component as [`crate::parse::parse_as_checked`] reads it, for a document
/// [`Parsed`] rejects.
#[derive(Debug)]
pub struct ParsedAsChecked;

impl Artifact for ParsedAsChecked {
    type Output = Result<Component, Diagnostic>;

    const NAME: &'static str = "svelte.parse.checked";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        crate::parse::parse_as_checked(context.source_text())
    }
}

/// The component as Prettier's Svelte plugin reads it.
///
/// A script the compiler rejects is read as TypeScript, with its errors in
/// [`Component::script_typescript_errors`]. A style sheet's error does not count, as the plugin
/// takes the sheet out first.
///
/// # Errors
///
/// The parse error outside the scripts.
pub fn parsed_reading_scripts_as_typescript<'a>(
    context: &'a DocumentContext<'_>,
) -> Result<&'a Component, &'a Diagnostic> {
    // Most documents parse, and are read once.
    context
        .get::<Parsed>()
        .as_ref()
        .or_else(|_| context.get::<ParsedAsTypeScript>().as_ref())
}

/// The component as an editor feature reads it: as [`parsed_reading_scripts_as_typescript`], or
/// the whole tree a parse error left, which the language server still serves.
///
/// # Errors
///
/// As [`parsed_reading_scripts_as_typescript`], where the error left no whole tree.
pub fn parsed_for_editor<'a>(
    context: &'a DocumentContext<'_>,
) -> Result<&'a Component, &'a Diagnostic> {
    match context.get::<Parsed>() {
        Ok(component) => Ok(component),
        Err(error) => error
            .kept()
            .map_or_else(|| context.get::<ParsedAsTypeScript>().as_ref(), Ok),
    }
}

pub static PLUGIN: Plugin = Plugin {
    identifier: "svelte.syntax",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[Dependency {
        identifier: "typescript.tree",
        requirement: concat!("=", env!("CARGO_PKG_VERSION")),
    }],
};

pub fn register(registry: &mut Registry) {
    registry.plugin(&PLUGIN);
    rsvelte_typescript_tree::register(registry);
    registry.artifact::<Parsed>();
    registry.artifact::<ParsedAsTypeScript>();
    registry.artifact::<ParsedAsChecked>();
}
