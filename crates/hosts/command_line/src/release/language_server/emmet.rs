//! The editor's `emmet` settings, with the user's files they name.

use std::path::{Path, PathBuf};

use rsvelte_emmet::configuration::Common;
use rsvelte_markup_emmet as markup;
use rsvelte_stylesheet_emmet as stylesheet;
use rsvelte_stylesheet_emmet::settings::Language;
use serde::Deserialize;
use serde_json::value::RawValue;

/// The section the router asks the editor for.
pub(super) const SECTION: &str = "emmet";

/// How the editor wants abbreviations.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Emmet {
    /// How abbreviations of markup are offered; `None` where they are not.
    pub(super) markup: Option<markup::settings::Settings>,
    /// How abbreviations of each style sheet language they are offered in are.
    stylesheets: Vec<(Language, stylesheet::settings::Settings)>,
    /// Whether the editor lists what is offered as snippets.
    pub(super) as_snippets: bool,
}

impl Default for Emmet {
    fn default() -> Self {
        Self::new(&Configuration::default(), None)
    }
}

/// The settings as the editor gives them, for all that read them.
#[derive(Default, Deserialize)]
struct Configuration {
    #[serde(flatten)]
    common: Common,
    #[serde(flatten)]
    markup: markup::configuration::Configuration,
    #[serde(flatten)]
    stylesheet: stylesheet::configuration::Configuration,
}

/// The user's files, for each that reads them.
#[derive(Default)]
struct Files {
    markup: markup::configuration::Files,
    stylesheet: stylesheet::configuration::Files,
}

impl Emmet {
    fn new(configuration: &Configuration, folder: Option<&Path>) -> Self {
        let Configuration {
            common,
            markup,
            stylesheet,
        } = configuration;
        let files = files(common, folder);
        Self {
            markup: (common.offers("html")).then(|| markup.settings(files.markup)),
            stylesheets: (Language::ALL.into_iter())
                .filter(|language| common.offers(language.name()))
                .map(|language| (language, stylesheet.settings(&files.stylesheet, language)))
                .collect(),
            as_snippets: common.show_suggestions_as_snippets,
        }
    }

    /// How abbreviations of `language` are offered; `None` where they are not.
    pub(super) fn stylesheet(&self, language: Language) -> Option<&stylesheet::settings::Settings> {
        (self.stylesheets.iter())
            .find(|(of, _)| *of == language)
            .map(|(_, settings)| settings)
    }

    /// The settings of `section` in the workspace `folder`, where it reads as them.
    pub(super) fn read(section: &RawValue, folder: Option<&Path>) -> Option<Self> {
        match serde_json::from_str(section.get()) {
            Ok(configuration) => Some(Self::new(&configuration, folder)),
            Err(error) => {
                eprintln!("rsvelte lsp: the `{SECTION}` settings do not read: {error}");
                None
            }
        }
    }
}

/// The user's files in the directories `common` names; one that does not read is left out.
fn files(common: &Common, folder: Option<&Path>) -> Files {
    let mut files = Files::default();
    for directory in common.extensions_path.iter() {
        let Some(directory) = resolved(directory, folder) else {
            continue;
        };
        let mut add = |name: &str, add: fn(&mut Files, &str) -> serde_json::Result<()>| {
            let path = directory.join(name);
            // A directory may hold only one of the two.
            let Ok(mut text) = std::fs::read_to_string(&path) else {
                return;
            };
            let read = json_strip_comments::strip(&mut text)
                .map_err(|error| error.to_string())
                .and_then(|()| add(&mut files, &text).map_err(|error| error.to_string()));
            if let Err(error) = read {
                eprintln!("rsvelte lsp: {} does not read: {error}", path.display());
            }
        };
        add("snippets.json", |files, text| {
            files.markup.add_snippets(text)?;
            files.stylesheet.add_snippets(text)
        });
        add("syntaxProfiles.json", |files, text| {
            files.markup.add_profiles(text)
        });
    }
    files
}

/// `directory` as an absolute path: `~` is the user's home, and another relative path starts at
/// the workspace `folder`.
fn resolved(directory: &str, folder: Option<&Path>) -> Option<PathBuf> {
    if let Some(rest) = directory.strip_prefix('~') {
        return Some(std::env::home_dir()?.join(rest.trim_start_matches(['/', '\\'])));
    }
    let path = Path::new(directory);
    if path.is_absolute() {
        return Some(path.to_owned());
    }
    Some(folder?.join(path))
}
