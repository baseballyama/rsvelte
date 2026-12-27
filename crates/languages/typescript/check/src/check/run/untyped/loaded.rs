//! The JavaScript components that files outside the run's documents load, such as the declarations
//! of a linked package.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

use super::relative;

/// Drops from `external` each component that one of `files` imports by a relative path, as
/// `drop_loaded` does for the documents. In `node_modules` such an import is a search too.
pub(in crate::check::run) fn drop_loaded_beside<'a>(
    files: impl Iterator<Item = &'a PathBuf>,
    external: &mut HashSet<PathBuf>,
) {
    let installed = |path: &Path| path.components().any(|c| c.as_os_str() == "node_modules");
    if external.iter().all(|path| installed(path)) {
        return;
    }
    for file in files.filter(|file| !installed(file)) {
        let Ok(source_type) = SourceType::from_path(file) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let allocator = Allocator::default();
        let program = Parser::new(&allocator, &text, source_type).parse().program;
        for import in crate::imports(&program) {
            if let Some(module) = relative(file, &import) {
                external.remove(&module);
            }
        }
    }
}
