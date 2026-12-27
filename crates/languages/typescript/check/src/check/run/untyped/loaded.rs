//! The JavaScript components that the files TypeScript loads import, such as the declarations of a
//! linked package.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use rsvelte_typescript_api::{Project, Session};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::super::mapped::normalized;
use super::relative;
use crate::Import;
use crate::check::CheckRequest;

/// Drops from `external` each component that one of the `loaded` files imports other than by a
/// search of `node_modules`, and what such a component imports so in turn. In `node_modules` a
/// relative import is a search too. `paths` are those of the documents. Without a `resolver`, a
/// project and its session, only relative imports are read.
///
/// # Errors
/// The checker fails.
pub(in crate::check::run) fn drop_imported(
    req: &CheckRequest<'_>,
    mut resolver: Option<(&mut Session, &Project)>,
    paths: &[PathBuf],
    mut loaded: Vec<PathBuf>,
    external: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let installed = |path: &Path| path.components().any(|c| c.as_os_str() == "node_modules");
    if external.iter().all(|path| installed(path)) {
        return Ok(());
    }
    let documents: HashMap<&Path, usize> = (paths.iter().enumerate())
        .map(|(file, path)| (path.as_path(), file))
        .collect();
    let mut packages = Packages::default();
    while let Some(file) = loaded.pop() {
        if installed(&file) {
            continue;
        }
        let read;
        let imports: Vec<(&Import, Option<u32>)> =
            if let Some(&document) = documents.get(file.as_path()) {
                (req.imports[document].iter())
                    .map(|checked| (&checked.import, Some(checked.position)))
                    .collect()
            } else {
                read = imports_of(req, &file);
                (read.iter().map(|(import, position)| (import, *position))).collect()
            };
        let mut modules: Vec<PathBuf> = (imports.iter())
            .filter_map(|(import, _)| relative(&file, import))
            .collect();
        if let Some((session, project)) = &mut resolver {
            let mut named = |import: &Import| {
                let specifier = import.specifier.as_str();
                specifier.starts_with('#')
                    || (project.paths.iter()).any(|(pattern, _)| matches(pattern, specifier))
                    || req.env.reader(Path::new(specifier)).is_some()
                        && packages.names_itself(&file, specifier)
            };
            let positions: Vec<u32> = (imports.iter())
                .filter(|(import, _)| relative(&file, import).is_none() && named(import))
                .filter_map(|(_, position)| *position)
                .collect();
            if !positions.is_empty() {
                let found = session.modules_at(project, &file, &positions)?;
                modules.extend(found.iter().flatten().map(|module| normalized(module)));
            }
        }
        for module in modules {
            if external.remove(&module) {
                loaded.push(module);
            }
        }
    }
    Ok(())
}

/// Whether a `pattern` of `compilerOptions.paths` takes `specifier`.
fn matches(pattern: &str, specifier: &str) -> bool {
    pattern
        .split_once('*')
        .map_or(pattern == specifier, |(start, end)| {
            specifier.len() >= start.len() + end.len()
                && specifier.starts_with(start)
                && specifier.ends_with(end)
        })
}

/// The names by which the files of each directory import their own package.
#[derive(Default)]
struct Packages(HashMap<PathBuf, Option<String>>);

#[derive(Deserialize)]
struct Package {
    name: Option<String>,
    exports: Option<IgnoredAny>,
}

impl Packages {
    /// Whether `specifier` in `file` names the file's own package, which it can where the package
    /// has `exports`.
    fn names_itself(&mut self, file: &Path, specifier: &str) -> bool {
        let Some(directory) = file.parent() else {
            return false;
        };
        let name = (self.0.entry(directory.to_owned())).or_insert_with(|| {
            let text = (directory.ancestors())
                .find_map(|above| std::fs::read(above.join("package.json")).ok())?;
            let package: Package = serde_json::from_slice(&text).ok()?;
            package.exports.and(package.name)
        });
        (name
            .as_deref()
            .and_then(|name| specifier.strip_prefix(name)))
        .is_some_and(|rest| rest.starts_with('/'))
    }
}

/// The modules the file at `path`, which is no document, names, and where the checker reads each,
/// in UTF-16 code units, unless it reads a projection of the file.
fn imports_of(req: &CheckRequest<'_>, path: &Path) -> Vec<(Import, Option<u32>)> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    if let Some(reader) = req.env.reader(path) {
        let imports = (reader.imports)(&text);
        return imports.into_iter().map(|import| (import, None)).collect();
    }
    let Ok(source_type) = SourceType::from_path(path) else {
        return Vec::new();
    };
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, &text, source_type).parse().program;
    (crate::imports(&program, &text).into_iter())
        .map(|import| {
            // Inside the string literal.
            let before = &text[..=import.at.start_offset as usize];
            let position = before.encode_utf16().count() as u32;
            (import, Some(position))
        })
        .collect()
}

#[cfg(test)]
mod tests;
