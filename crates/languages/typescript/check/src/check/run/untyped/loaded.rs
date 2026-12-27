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
use super::{is_relative, relative};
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
            let bare = || (imports.iter()).filter(|(import, _)| !is_relative(&import.specifier));
            modules.extend(bare().filter_map(|(import, _)| mapped(project, &import.specifier)));
            let positions: Vec<u32> = bare()
                .filter(|(import, _)| packages.maps(req, &file, &import.specifier))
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

/// The file outside `node_modules` that `compilerOptions.paths` of `project` gives `specifier`: the
/// first of the targets of its longest pattern that is one.
fn mapped(project: &Project, specifier: &str) -> Option<PathBuf> {
    let (_, targets, star) = (project.paths.iter())
        .filter_map(|(pattern, targets)| {
            let (length, star) = matched(pattern, specifier)?;
            Some((length, targets, star))
        })
        .max_by_key(|&(length, ..)| length)?;
    (targets.iter())
        .map(|target| normalized(Path::new(&target.to_string_lossy().replacen('*', star, 1))))
        .find(|target| target.is_file())
        .filter(|target| !installed(target))
}

/// What the star of `pattern` stands for in `specifier`, and how much of the pattern comes before
/// it, which orders the patterns that match.
fn matched<'s>(pattern: &str, specifier: &'s str) -> Option<(usize, &'s str)> {
    let Some((start, end)) = pattern.split_once('*') else {
        return (pattern == specifier).then_some((usize::MAX, ""));
    };
    let star = specifier.strip_prefix(start)?.strip_suffix(end)?;
    Some((start.len(), star))
}

/// What the `package.json` of each directory's files maps.
#[derive(Default)]
struct Packages(HashMap<PathBuf, Package>);

#[derive(Default, Deserialize)]
struct Package {
    name: Option<String>,
    exports: Option<IgnoredAny>,
    /// Whether its text names a component, which an entry without the extension can then reach.
    #[serde(skip)]
    names_component: bool,
}

impl Packages {
    /// Whether the package of `file` may map `specifier` to a component: by its `imports`, or by
    /// its `exports` where the specifier names the package itself.
    fn maps(&mut self, req: &CheckRequest<'_>, file: &Path, specifier: &str) -> bool {
        let Some(directory) = file.parent() else {
            return false;
        };
        if !self.0.contains_key(directory) {
            let package = Package::above(req, directory).unwrap_or_default();
            self.0.insert(directory.to_owned(), package);
        }
        let package = &self.0[directory];
        let own = || {
            let name = package
                .name
                .as_deref()
                .filter(|_| package.exports.is_some());
            (name.and_then(|name| specifier.strip_prefix(name)))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        (package.names_component || req.env.reader(Path::new(specifier)).is_some())
            && (specifier.starts_with('#') || own())
    }
}

impl Package {
    /// The nearest one at or above `directory`; none where its text does not parse.
    fn above(req: &CheckRequest<'_>, directory: &Path) -> Option<Self> {
        let text = (directory.ancestors())
            .find_map(|above| std::fs::read_to_string(above.join("package.json")).ok())?;
        let package: Self = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let names_component = (req.env.readers.iter()).any(|it| text.contains(it.extension));
        Some(Self {
            names_component,
            ..package
        })
    }
}

fn installed(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == "node_modules")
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
