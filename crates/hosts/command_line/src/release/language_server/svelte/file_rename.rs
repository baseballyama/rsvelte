//! The module names in components an editor rewrites before it renames or moves files. The
//! checker's server rewrites those of the other scripts, but none in a component.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use oxc_language_server::uri_utils::{file_path_to_uri, uri_to_file_path};
use oxc_resolver::{ResolveOptions, Resolver};
use rsvelte_svelte_editor::imports;
use tower_lsp_server::gen_lsp_types::{
    FileOperationFilter, FileOperationOptions, FileOperationPattern,
    FileOperationRegistrationOptions, FileRename, TextEdit, WorkspaceEdit, WorkspaceOptions,
};

use super::Svelte;
use crate::commands::files::{Walk, find};
use crate::release::language_server::convert;

/// That the editor asks before it renames any file or folder on the disk.
pub(super) fn capability() -> WorkspaceOptions {
    let every_file = FileOperationFilter {
        scheme: Some("file".to_owned()),
        pattern: FileOperationPattern {
            glob: "**/*".to_owned(),
            matches: None,
            options: None,
        },
    };
    WorkspaceOptions {
        file_operations: Some(FileOperationOptions {
            will_rename: Some(FileOperationRegistrationOptions {
                filters: vec![every_file],
            }),
            ..FileOperationOptions::default()
        }),
        ..WorkspaceOptions::default()
    }
}

impl Svelte {
    /// The new module names of the components below the workspace folders, for their paths before
    /// the move, as the old paths still resolve; `None` where no name changes.
    pub(super) fn renamed(&self, files: &[FileRename]) -> Option<WorkspaceEdit> {
        let moves: Vec<(PathBuf, PathBuf)> = (files.iter())
            .filter_map(|file| {
                let from = uri_to_file_path(&file.old_uri)?.into_owned();
                Some((from, uri_to_file_path(&file.new_uri)?.into_owned()))
            })
            .collect();
        let folders = self
            .folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let folders: Vec<&str> = folders
            .iter()
            .filter_map(|folder| folder.to_str())
            .collect();
        let walk = Walk { ignore_files: &[] };
        let is_component = |path: &Path| path.extension().is_some_and(|e| e == "svelte");
        let components = find(&folders, &walk, &is_component).ok()?;
        // The paths as the editor names them, as the moves do.
        let resolver = Resolver::new(ResolveOptions {
            symlinks: false,
            ..crate::imports::options()
        });
        let mut changes = HashMap::new();
        for component in components {
            let Some(uri) = file_path_to_uri(&component) else {
                continue;
            };
            let open = self
                .open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&uri)
                .cloned();
            let Some(text) =
                open.or_else(|| std::fs::read_to_string(&component).ok().map(Into::into))
            else {
                continue;
            };
            let edits = renamed_in(&component, &text, &moves, &resolver);
            if !edits.is_empty() {
                changes.insert(uri, edits);
            }
        }
        (!changes.is_empty()).then(|| WorkspaceEdit {
            changes: Some(changes),
            ..WorkspaceEdit::default()
        })
    }
}

/// The edits to the module names of the component at `path` after `moves`.
fn renamed_in(
    path: &Path,
    text: &str,
    moves: &[(PathBuf, PathBuf)],
    resolver: &Resolver,
) -> Vec<TextEdit> {
    let parsed = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text)
        .or_else(|_| rsvelte_svelte_syntax::parse::parse_for_editor(text));
    let Ok(component) = parsed else {
        return Vec::new();
    };
    let (Some(folder), Some(moved_folder)) = (
        path.parent(),
        moved(path, moves).parent().map(Path::to_path_buf),
    ) else {
        return Vec::new();
    };
    let lines = convert::lines(text);
    let mut edits = Vec::new();
    for name in imports::relative(&component, text) {
        let Ok(target) = resolver.resolve(folder, name.text) else {
            continue;
        };
        let target = target.path();
        let moved_target = moved(target, moves);
        if folder == moved_folder && target == moved_target {
            continue;
        }
        let new = imports::renamed(name.text, target, &moved_folder, &moved_target);
        if let Some(new) = new.filter(|new| new != name.text) {
            edits.push(TextEdit::new(convert::range(&lines, name.span), new));
        }
    }
    edits
}

/// Where `path` is after `moves`, which move a file or a folder with what is in it.
fn moved(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    for (from, to) in moves {
        if let Ok(rest) = path.strip_prefix(from) {
            return if rest.as_os_str().is_empty() {
                to.clone()
            } else {
                to.join(rest)
            };
        }
    }
    path.to_path_buf()
}
