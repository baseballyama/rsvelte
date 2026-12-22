//! The files below the workspace folders, with the editor's text of those it has open, and the
//! module names their scripts import.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use oxc_allocator::Allocator;
use oxc_language_server::uri_utils::file_path_to_uri;
use oxc_parser::Parser;
use oxc_resolver::{ResolveOptions, Resolver};
use oxc_span::SourceType;
use rsvelte_svelte_editor::imports::{self, Specifier};
use tower_lsp_server::gen_lsp_types::Uri;

use super::Svelte;
use crate::commands::files::{Walk, find};

/// A file below a workspace folder.
pub(super) struct Source {
    pub(super) path: PathBuf,
    pub(super) uri: Uri,
    /// The editor's text where it is open, else the file's.
    pub(super) text: Arc<str>,
}

impl Svelte {
    /// Each file below the workspace folders that `wanted` takes.
    pub(super) fn sources(&self, wanted: &dyn Fn(&Path) -> bool) -> Vec<Source> {
        let folders = (self.folders.lock().unwrap_or_else(PoisonError::into_inner)).clone();
        let folders: Vec<&str> = folders.iter().filter_map(|f| f.to_str()).collect();
        let walk = Walk { ignore_files: &[] };
        let Ok(paths) = find(&folders, &walk, wanted) else {
            return Vec::new();
        };
        (paths.into_iter())
            .filter_map(|path| {
                let uri = file_path_to_uri(&path)?;
                let text = self.text(&uri).or_else(|| {
                    let text = std::fs::read_to_string(&path).ok()?;
                    Some(text.into())
                })?;
                Some(Source { path, uri, text })
            })
            .collect()
    }
}

/// The resolver of module names, which names the paths as the editor does.
pub(super) fn resolver() -> Resolver {
    Resolver::new(ResolveOptions {
        symlinks: false,
        ..crate::imports::options()
    })
}

/// Whether `path` is a component.
pub(super) fn is_component(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "svelte")
}

/// Whether `path` is a component or a script that imports modules.
pub(super) fn imports_modules(path: &Path) -> bool {
    const SCRIPTS: &[&str] = &[
        "svelte", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs",
    ];
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| SCRIPTS.contains(&extension))
}

/// Each module name the file at `path` with `text` imports, exports from or loads, in source
/// order; none where it does not parse.
pub(super) fn module_names<'t>(path: &Path, text: &'t str) -> Vec<Specifier<'t>> {
    if is_component(path) {
        let parsed = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text)
            .or_else(|_| rsvelte_svelte_syntax::parse::parse_for_editor(text));
        return parsed.map_or_else(|_| Vec::new(), |c| imports::of_component(&c, text));
    }
    let Ok(source_type) = SourceType::from_path(path) else {
        return Vec::new();
    };
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, source_type).parse();
    imports::of_program(&parsed.program, text)
}
