//! The editor's `emmet` settings that no language owns, under Visual Studio Code's names.

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Common {
    show_expanded_abbreviation: Option<String>,
    exclude_languages: Vec<String>,
    /// Whether an editor marks what is offered as a snippet.
    pub show_suggestions_as_snippets: bool,
    /// The directories of the user's `snippets.json` and `syntaxProfiles.json`.
    pub extensions_path: Names,
}

impl Common {
    /// Whether abbreviations are offered in `language`, inside a component.
    #[must_use]
    pub fn offers(&self, language: &str) -> bool {
        let excluded = |name: &String| name == language || name == "svelte";
        self.show_expanded_abbreviation.as_deref() != Some("never")
            && !self.exclude_languages.iter().any(excluded)
    }
}

/// Names in a list, or in one text with commas between them.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Names {
    List(Vec<String>),
    Text(String),
}

impl Default for Names {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl Names {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        let (list, text) = match self {
            Self::List(list) => (list.as_slice(), ""),
            Self::Text(text) => (&[][..], text.as_str()),
        };
        (list.iter().map(String::as_str))
            .chain(text.split(','))
            .map(str::trim)
            .filter(|name| !name.is_empty())
    }
}
