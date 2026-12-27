//! The custom properties of the style sheets that `svelte.plugin.css.globals` names, which
//! complete in each component.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use rsvelte_stylesheet_emmet::settings::Language;
use rsvelte_svelte_editor::stylesheet::completion::{Global, custom_properties};

use super::Svelte;
use crate::commands::files::{Walk, find};

/// How long the files a glob found stay its files: a walk is too slow for each key, and not every
/// editor tells of a new file.
const WALK_AGAIN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Globals {
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    /// The setting and the folders that `files` are of, and when they were found.
    found: Option<(String, Vec<PathBuf>, Instant)>,
    /// Each file, with the name an editor shows.
    files: Vec<(PathBuf, String)>,
    /// What each file declares, as of the time it was changed.
    declared: HashMap<PathBuf, (SystemTime, Vec<Global>)>,
}

impl Svelte {
    /// The custom properties of the files `setting` names in the workspace folders.
    pub(super) fn globals(&self, setting: &str) -> Vec<Global> {
        if setting.trim().is_empty() {
            return Vec::new();
        }
        let folders = (self.folders.lock().unwrap_or_else(PoisonError::into_inner)).clone();
        let mut kept = (self.globals.kept.lock()).unwrap_or_else(PoisonError::into_inner);
        kept.find(setting, folders);
        kept.read()
    }
}

impl Kept {
    fn find(&mut self, setting: &str, folders: Vec<PathBuf>) {
        let current = (self.found.as_ref()).is_some_and(|(of, below, at)| {
            of == setting && *below == folders && at.elapsed() < WALK_AGAIN
        });
        if current {
            return;
        }
        self.files.clear();
        for folder in &folders {
            for pattern in setting.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                for file in named(folder, pattern) {
                    let shown = file.strip_prefix(folder).unwrap_or(&file);
                    let shown = shown.to_string_lossy().into_owned();
                    if !self.files.iter().any(|(known, _)| *known == file) {
                        self.files.push((file, shown));
                    }
                }
            }
        }
        let files = &self.files;
        (self.declared).retain(|file, _| files.iter().any(|(known, _)| known == file));
        self.found = Some((setting.to_owned(), folders, Instant::now()));
    }

    /// What the files declare, each read again where it changed.
    fn read(&mut self) -> Vec<Global> {
        let mut globals = Vec::new();
        for (file, shown) in &self.files {
            let Ok(changed) = std::fs::metadata(file).and_then(|metadata| metadata.modified())
            else {
                continue;
            };
            let known = (self.declared.get(file)).is_some_and(|(read, _)| *read == changed);
            if !known {
                let Ok(text) = std::fs::read_to_string(file) else {
                    continue;
                };
                let declared = (custom_properties(&text, language(file)).into_iter())
                    .map(|(name, value)| Global {
                        name,
                        value,
                        file: shown.clone(),
                    })
                    .collect();
                self.declared.insert(file.clone(), (changed, declared));
            }
            if let Some((_, declared)) = self.declared.get(file) {
                globals.extend_from_slice(declared);
            }
        }
        globals
    }
}

/// The files that `pattern`, a path or a glob, names in `folder`.
fn named(folder: &Path, pattern: &str) -> Vec<PathBuf> {
    let parts: Vec<&str> = pattern.split('/').collect();
    let Some(wild) = parts.iter().position(|part| part.contains('*')) else {
        return vec![folder.join(pattern)];
    };
    // The walk starts below what the glob names outright, which the glob then does not match.
    let fixed = parts[..wild].join("/");
    let start = if fixed.is_empty() && pattern.starts_with('/') {
        PathBuf::from("/")
    } else {
        folder.join(fixed)
    };
    let glob = parts[wild..].join("/");
    let matches = |path: &Path| {
        (path.strip_prefix(&start).ok())
            .and_then(Path::to_str)
            .is_some_and(|path| fast_glob::glob_match(&glob, path.replace('\\', "/")))
    };
    (start.to_str())
        .and_then(|start| find(&[start], &Walk { ignore_files: &[] }, &matches).ok())
        .unwrap_or_default()
}

fn language(file: &Path) -> Language {
    match file.extension().and_then(|extension| extension.to_str()) {
        Some("scss") => Language::Scss,
        Some("less") => Language::Less,
        Some("sass") => Language::Indented,
        _ => Language::Standard,
    }
}
