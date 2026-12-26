//! What an editor sets of Emmet for a style sheet, with the defaults Visual Studio Code gives.

use std::collections::BTreeMap;

use crate::snippets::Snippets;

/// The language of a style sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Standard,
    Scss,
    Less,
    /// Sass with indentation in the place of braces.
    Indented,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::Standard, Self::Scss, Self::Less, Self::Indented];

    /// The name an editor's settings call it by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Standard => "css",
            Self::Scss => "scss",
            Self::Less => "less",
            Self::Indented => "sass",
        }
    }
}

/// The settings of the abbreviations of one language.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub snippets: Snippets,
    /// What parts a property from its value.
    pub between: String,
    /// What ends a property.
    pub after: String,
    /// Whether a color is written `#fff` where it can be.
    pub has_short_colors: bool,
    /// The unit of a number without a point.
    pub whole_unit: String,
    /// The unit of a number with a point.
    pub fraction_unit: String,
    pub unit_aliases: BTreeMap<String, String>,
    /// How much a name is like a snippet's at least, from 0 to 1.
    pub least_likeness: f64,
}

impl Settings {
    /// The default settings of `language`.
    #[must_use]
    pub fn new(language: Language) -> Self {
        let after = if language == Language::Indented {
            ""
        } else {
            ";"
        };
        let aliases = [("e", "em"), ("p", "%"), ("x", "ex"), ("r", "rem")];
        Self {
            snippets: Snippets::default(),
            between: ": ".to_owned(),
            after: after.to_owned(),
            has_short_colors: true,
            whole_unit: "px".to_owned(),
            fraction_unit: "em".to_owned(),
            unit_aliases: (aliases.iter())
                .map(|&(alias, unit)| (alias.to_owned(), unit.to_owned()))
                .collect(),
            least_likeness: 0.3,
        }
    }
}
