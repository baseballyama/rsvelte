//! What the Emmet abbreviations of every language share: the tab stops of an expansion, what an
//! editor offers for one, and the editor's settings that no language owns.

use std::ops::Range;

pub mod configuration;
pub mod stops;
mod vendor {
    // Printed by `oracle.ts emmet-data`, one row a line.
    #[rustfmt::skip]
    pub(crate) mod data;
}

/// The element names an abbreviation of markup starts with, and one of a style sheet does not.
pub fn tags() -> impl ExactSizeIterator<Item = &'static str> + Clone {
    vendor::data::STRINGS.iter(vendor::data::TAGS)
}

/// Whether `name` is one of the [`tags`].
#[must_use]
pub fn is_tag(name: &str) -> bool {
    vendor::data::STRINGS.contains(vendor::data::TAGS, name)
}

/// An expansion an editor offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    /// The bytes of the line it replaces.
    pub replaced: Range<usize>,
    /// The expansion, with tab stops such as `${1}`.
    pub snippet: String,
    /// The expansion as it looks, with a `|` for a tab stop.
    pub documentation: String,
    pub sort_text: Option<String>,
    /// What an editor matches the typed text against, when not the label.
    pub filter_text: Option<String>,
}

impl Completion {
    /// The offer of `expansion`, whose tab stops are as Emmet writes them.
    #[must_use]
    pub fn new(label: String, replaced: Range<usize>, expansion: &str) -> Self {
        Self {
            label,
            replaced,
            snippet: stops::escaped(&stops::with_last(expansion)),
            documentation: stops::shown(expansion),
            sort_text: None,
            filter_text: None,
        }
    }
}
