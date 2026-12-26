//! The editor's `emmet` settings, with the user's files they name.

use std::path::{Path, PathBuf};

use rsvelte_markup_emmet::configuration::{Configuration, Files};
use rsvelte_markup_emmet::settings::Settings;
use serde_json::value::RawValue;

/// The section the router asks the editor for.
pub(super) const SECTION: &str = "emmet";

/// How the editor wants abbreviations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Emmet {
    /// How abbreviations of markup are offered; `None` where they are not.
    pub(super) markup: Option<Settings>,
    /// Whether the editor lists what is offered as snippets.
    pub(super) as_snippets: bool,
}

impl Default for Emmet {
    fn default() -> Self {
        Self::new(&Configuration::default(), None)
    }
}

impl Emmet {
    fn new(configuration: &Configuration, folder: Option<&Path>) -> Self {
        Self {
            markup: configuration.settings(files(configuration, folder)),
            as_snippets: configuration.show_suggestions_as_snippets,
        }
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

/// The user's files in the directories `configuration` names; one that does not read is left out.
fn files(configuration: &Configuration, folder: Option<&Path>) -> Files {
    let mut files = Files::default();
    for directory in configuration.extensions_path.iter() {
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
        add("snippets.json", Files::add_snippets);
        add("syntaxProfiles.json", Files::add_profiles);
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
