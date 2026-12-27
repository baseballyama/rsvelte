//! The JavaScript components that the files TypeScript loads import, such as the declarations of a
//! linked package.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

use super::relative;
use crate::Import;
use crate::check::CheckRequest;

/// Drops from `external` each component that one of the `loaded` files imports by a relative path,
/// and what such a component imports so in turn. In `node_modules` a relative import is a search
/// too. `paths` are those of the documents.
pub(in crate::check::run) fn drop_imported(
    req: &CheckRequest<'_>,
    paths: &[PathBuf],
    mut loaded: Vec<PathBuf>,
    external: &mut HashSet<PathBuf>,
) {
    let installed = |path: &Path| path.components().any(|c| c.as_os_str() == "node_modules");
    if external.iter().all(|path| installed(path)) {
        return;
    }
    let documents: HashMap<&Path, usize> = (paths.iter().enumerate())
        .map(|(file, path)| (path.as_path(), file))
        .collect();
    while let Some(file) = loaded.pop() {
        if installed(&file) {
            continue;
        }
        let read;
        let imports: Vec<&Import> = if let Some(&document) = documents.get(file.as_path()) {
            (req.imports[document].iter())
                .map(|checked| &checked.import)
                .collect()
        } else {
            read = imports_of(req, &file);
            read.iter().collect()
        };
        for module in imports
            .into_iter()
            .filter_map(|import| relative(&file, import))
        {
            if external.remove(&module) {
                loaded.push(module);
            }
        }
    }
}

/// The modules the file at `path`, which is no document, names.
fn imports_of(req: &CheckRequest<'_>, path: &Path) -> Vec<Import> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let name = path.to_string_lossy();
    let mut languages = req.env.imports.iter();
    if let Some((_, imports)) = languages.find(|(extension, _)| name.ends_with(extension)) {
        return imports(&text);
    }
    let Ok(source_type) = SourceType::from_path(path) else {
        return Vec::new();
    };
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, &text, source_type).parse().program;
    crate::imports(&program, &text)
}
