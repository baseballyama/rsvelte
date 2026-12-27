//! Emmet abbreviations of markup, such as `ul>li*3`: finds the one being typed on a line, expands
//! it and lists what an editor offers for it, as `@vscode/emmet-helper` does with `emmet`.
//!
//! An abbreviation is cut into tokens, read as a tree of statements, unrolled into nodes, one for
//! each repetition, resolved against the snippets, and printed.

pub mod configuration;
mod extract;
mod lorem;
mod modifiers;
mod parse;
mod print;
mod resolve;
pub mod settings;
mod suggest;
mod tokens;
mod unroll;
mod vendor {
    // Printed by `oracle.ts emmet-data`, one row a line.
    #[rustfmt::skip]
    pub(crate) mod data;
}

pub use lorem::Random;
use settings::{Filters, Settings};
pub use suggest::complete;

/// `abbreviation` as markup with tab stops such as `${1}`; `None` where it does not read as one.
fn expand(
    abbreviation: &str,
    settings: &Settings,
    filters: Filters,
    random: &mut Random,
) -> Option<String> {
    let mut nodes = unroll::unrolled(abbreviation, settings)?;
    resolve::resolve(&mut nodes, settings);
    modifiers::transform(&mut nodes, settings, filters, random);
    Some(print::printed(&nodes, settings, filters))
}
