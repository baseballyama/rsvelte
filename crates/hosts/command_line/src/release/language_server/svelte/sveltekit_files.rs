//! The route files of a `SvelteKit` project that the editor asks to create, as the official
//! Svelte extension's commands create them, answered under a method outside the protocol.

use std::path::{Path, PathBuf};

use oxc_language_server::uri_utils::{file_path_to_uri, uri_to_file_path};
use rsvelte_svelte_editor::sveltekit_files::{Language, Project, RouteFile};
use serde::Deserialize;
use tower_lsp_server::gen_lsp_types::{
    CreateFile, CreateFileOptions, DocumentChange, OptionalVersionedTextDocumentIdentifier,
    Position, Range, TextDocumentEdit, TextDocumentIdentifier, TextEdit, Uri, WorkspaceEdit,
};
use tower_lsp_server::jsonrpc::Result;

use super::Svelte;

/// The method the rsvelte extension asks to create route files.
pub(super) const METHOD: &str = "$/createSvelteKitFiles";

/// The folder to create them in, and the names of the files, such as `page` or `layoutLoad`.
#[derive(Deserialize)]
pub(super) struct Asked {
    directory: Uri,
    files: Vec<String>,
}

impl Svelte {
    /// The edit that creates each file of `asked` that does not exist yet, with its text; `None`
    /// for a directory that is no path or a name that is no route file.
    #[expect(
        clippy::unused_self,
        reason = "a method outside the protocol is a method of the server"
    )]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a method outside the protocol gets its parameters owned"
    )]
    pub(super) fn sveltekit_files(
        &self,
        asked: Asked,
    ) -> impl Future<Output = Result<Option<WorkspaceEdit>>> + Send {
        std::future::ready(Ok(edit(&asked)))
    }
}

fn edit(asked: &Asked) -> Option<WorkspaceEdit> {
    let directory = uri_to_file_path(&asked.directory)?;
    let project = project(&directory);
    let mut changes = Vec::new();
    for name in &asked.files {
        let file = RouteFile::ALL
            .into_iter()
            .find(|file| file.name() == name)?;
        let path = directory.join(file.file_name(project.language.is_typescript()));
        if path.exists() {
            continue;
        }
        let uri = file_path_to_uri(&path)?;
        changes.push(DocumentChange::CreateFile(CreateFile {
            uri: uri.clone(),
            options: Some(CreateFileOptions {
                overwrite: Some(false),
                ignore_if_exists: Some(true),
            }),
            annotation_id: None,
        }));
        let start = Position::new(0, 0);
        changes.push(DocumentChange::TextDocumentEdit(TextDocumentEdit {
            text_document: OptionalVersionedTextDocumentIdentifier {
                version: None,
                text_document_identifier: TextDocumentIdentifier { uri },
            },
            edits: vec![
                TextEdit::new(Range::new(start, start), file.text(project).to_owned()).into(),
            ],
        }));
    }
    Some(WorkspaceEdit {
        document_changes: Some(changes),
        ..WorkspaceEdit::default()
    })
}

/// What the files in `directory` are written for, as the official extension reads it: TypeScript
/// where the nearest `tsconfig.json` is no farther than the nearest `jsconfig.json`, and the
/// types and modules of the `SvelteKit` the nearest `package.json` that names it asks for. A
/// version it cannot read counts as the latest.
pub(super) fn project(directory: &Path) -> Project {
    let tsconfig = nearest(directory, "tsconfig.json");
    let jsconfig = nearest(directory, "jsconfig.json");
    let typescript = tsconfig.as_ref().is_some_and(|tsconfig| {
        jsconfig.is_none_or(|jsconfig| tsconfig.as_os_str().len() >= jsconfig.as_os_str().len())
    });
    Project {
        // `rsvelte typecheck` needs TypeScript 7.1, and `satisfies` came in 4.9.
        language: if typescript {
            Language::TypeScriptWithSatisfies
        } else {
            Language::JavaScript
        },
        kit: kit_version(directory).unwrap_or((u64::MAX, 0)),
    }
}

/// The file `name` in `directory` or the nearest directory above it.
fn nearest(directory: &Path, name: &str) -> Option<PathBuf> {
    directory
        .ancestors()
        .map(|ancestor| ancestor.join(name))
        .find(|path| path.is_file())
}

/// The major and minor version of `@sveltejs/kit` that the nearest `package.json` naming it asks
/// for, as `semver.coerce` reads the range; `None` where none names it or it names no version.
fn kit_version(directory: &Path) -> Option<(u64, u64)> {
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct Manifest {
        #[serde(default)]
        dependencies: std::collections::HashMap<String, String>,
        #[serde(default)]
        dev_dependencies: std::collections::HashMap<String, String>,
    }
    let range = directory.ancestors().find_map(|ancestor| {
        let text = std::fs::read_to_string(ancestor.join("package.json")).ok()?;
        let manifest: Manifest = serde_json::from_str(&text).ok()?;
        let name = "@sveltejs/kit";
        (manifest.dev_dependencies.get(name))
            .or_else(|| manifest.dependencies.get(name))
            .cloned()
    })?;
    if ["latest", "catalog:", "http"]
        .iter()
        .any(|word| range.contains(word))
    {
        return None;
    }
    coerced(&range)
}

/// The major and minor of the first version in `range`, as `semver.coerce` finds it.
fn coerced(range: &str) -> Option<(u64, u64)> {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &range[range.find(|c: char| c.is_ascii_digit())?..];
    let (major, after) = rest.split_at(digits(rest));
    let minor = (after.strip_prefix('.'))
        .map(|minor| &minor[..digits(minor)])
        .filter(|minor| !minor.is_empty());
    Some((
        major.parse().ok()?,
        minor.map_or(Some(0), |minor| minor.parse().ok())?,
    ))
}

#[cfg(test)]
mod tests;
