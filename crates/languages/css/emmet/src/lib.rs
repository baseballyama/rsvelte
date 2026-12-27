//! Emmet abbreviations of style sheets, such as `m10+p5`: finds the one being typed on a line,
//! expands it and lists what an editor offers for it, as `@vscode/emmet-helper` does with `emmet`.
//!
//! An abbreviation is cut into tokens, read as properties with values, resolved against the
//! snippets, whose names it need only be like, and printed.

pub mod configuration;
mod extract;
mod parse;
mod print;
mod resolve;
pub mod settings;
mod snippets;
mod suggest;
mod tokens;
mod vendor {
    // Printed by `oracle.ts emmet-data`, one row a line.
    #[rustfmt::skip]
    pub(crate) mod data;
}

use settings::Settings;
pub use snippets::Snippets;
pub use suggest::complete;

/// What an abbreviation is typed as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Property,
    /// A value after a `:`, where no property can stand.
    Value,
}

/// `abbreviation` as properties with tab stops such as `${1}`; `None` where it does not read as
/// one, or as nothing that can stand at `place`.
fn expand(abbreviation: &str, place: Place, settings: &Settings) -> Option<String> {
    let mut nodes = parse::nodes(abbreviation).ok()?;
    for node in &mut nodes {
        resolve::resolve(node, settings);
    }
    let is_property = nodes.iter().any(|node| node.name.is_some());
    if place == Place::Value && (is_property || abbreviation.starts_with('@')) {
        return None;
    }
    Some(print::printed(&nodes, settings))
}
