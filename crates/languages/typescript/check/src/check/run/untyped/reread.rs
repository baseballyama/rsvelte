//! What an import of each JavaScript component TypeScript does not load reads: the ambient module
//! that declares it, else `any`. The checker finds this at the component's own path, so that
//! every reference to the component reads it. The source of one the tsconfig selects is checked at
//! a path no import names.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{Layer, Session};

use super::super::declared::{is_source, source_path};
use super::super::mapped::{Faces, normalized, write_faces};
use super::super::shares::Modules;
use super::{
    CheckedImport, UNTYPED, UntypedDocuments, UntypedImport, UntypedJavaScript, ambient,
    drop_imported, imports,
};
use crate::check::CheckRequest;

/// The run's documents and its overlay, to read them again.
pub(in crate::check::run) struct Rereading<'a> {
    pub(in crate::check::run) req: &'a CheckRequest<'a>,
    pub(in crate::check::run) root: &'a Path,
    pub(in crate::check::run) paths: &'a [PathBuf],
    pub(in crate::check::run) overlay: &'a Path,
    /// The overlay's roots and the extensions of the content mappers.
    pub(in crate::check::run) probed: (&'a [PathBuf], &'a BTreeSet<&'a str>),
    /// The text of the overlay's tsconfig from its roots, without the content mappers.
    pub(in crate::check::run) config: &'a dyn Fn(&[PathBuf]) -> String,
}

/// The untyped imports, and what each component they name reads as.
#[derive(Default)]
pub(in crate::check::run) struct Reading<'a> {
    pub(in crate::check::run) untyped: Vec<UntypedImport<'a>>,
    pub(in crate::check::run) faces: Faces,
}

impl<'a> Rereading<'a> {
    /// What the imports read, as `modules` resolve them where they are known; without them no
    /// ambient module is. Of `untyped`, those that an import of a typed document loads are
    /// dropped.
    ///
    /// # Errors
    /// The checker fails.
    pub(in crate::check::run) fn read(
        &self,
        session: &mut Session,
        layer: &mut Layer,
        modules: Option<&Modules>,
        untyped: &mut UntypedDocuments,
    ) -> Result<Reading<'a>, String> {
        if !untyped.any() {
            return Ok(Reading::default());
        }
        let mut found = Vec::new();
        let mut declared = ambient::Declared::new();
        if let Some(modules) = modules {
            if matches!(
                untyped.kind,
                UntypedJavaScript::None | UntypedJavaScript::Packages
            ) {
                drop_loaded(self.req, self.paths, modules, &mut untyped.external)?;
            }
            found = imports(self.req, modules, untyped);
            let (overlay, probed) = (self.overlay, self.probed);
            declared = ambient::declared(session, layer, overlay, probed, self.config, &mut found)?;
            // The checker says itself what an ambient module lacks.
            found.retain(|import| !matches!(declared.get(&import.module), Some(Some(_))));
        }
        Ok(Reading {
            untyped: found,
            faces: self.faces(untyped, &declared),
        })
    }

    /// The store with `faces`, in place of `store`.
    ///
    /// # Errors
    /// The store cannot be written.
    pub(in crate::check::run) fn write(
        &self,
        faces: &Faces,
        store: (&Path, u32),
    ) -> Result<PathBuf, String> {
        write_faces(self.req, self.root, self.paths, faces, store)
    }

    fn faces(&self, untyped: &UntypedDocuments, declared: &ambient::Declared) -> Faces {
        let all = (untyped.javascript.iter()).filter(|_| untyped.kind == UntypedJavaScript::All);
        let checked: HashSet<&PathBuf> = self.paths.iter().collect();
        // Which component an augmentation names is not known before a check.
        let augmented = (self.req.imports.iter().flatten()).any(|checked| {
            let import = &checked.import;
            import.augments && self.req.env.reader(Path::new(&import.specifier)).is_some()
        });
        (untyped.external.iter())
            .chain(all.filter(|path| !checked.contains(path)))
            .map(|path| {
                let face = declared.get(path).cloned().flatten();
                (
                    path.clone(),
                    face.unwrap_or_else(|| untyped_face(augmented)),
                )
            })
            .collect()
    }
}

/// Where the checker reads each document at `paths`: where all JavaScript is `untyped`, the source
/// of a JavaScript one that TypeScript loads is apart from what its importers read.
pub(in crate::check::run) fn apart(
    req: &CheckRequest<'_>,
    paths: Vec<PathBuf>,
    untyped: &mut UntypedDocuments,
    layer: &mut Layer,
) -> Vec<PathBuf> {
    if untyped.kind != UntypedJavaScript::All {
        return paths;
    }
    (paths.into_iter().enumerate())
        .map(|(index, path)| {
            // The run may have given an import of the document its declaration already.
            if !untyped.javascript.contains(&path)
                || untyped.external.contains(&path)
                || is_source(&path)
            {
                return path;
            }
            let source = source_path(&path);
            layer
                .files
                .insert(source.clone(), req.text(index).to_owned());
            untyped.javascript.insert(source.clone());
            source
        })
        .collect()
}

/// The text of a module that is `any` as a whole: a value, a type and a namespace. The checker
/// refuses to augment one only where it is no namespace, so an `augmented` one is none.
fn untyped_face(augmented: bool) -> String {
    let namespace = if augmented {
        String::new()
    } else {
        format!("declare namespace {UNTYPED} {{}}\n")
    };
    format!(
        "declare const {UNTYPED}: any;\ntype {UNTYPED} = any;\n{namespace}export = {UNTYPED};\n"
    )
}

/// Drops from `external` each document an import of a typed document reaches other than by a
/// search of `node_modules`: TypeScript loads a JavaScript file such an import reaches, whatever
/// else reaches it, and svelte-check reads only that import's resolution, not its link.
fn drop_loaded(
    req: &CheckRequest<'_>,
    paths: &[PathBuf],
    modules: &[(usize, Vec<Option<PathBuf>>)],
    external: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let mut loaded = Vec::new();
    for (file, modules) in modules {
        for (CheckedImport { import, .. }, module) in req.imports[*file].iter().zip(modules) {
            if let Some(module) = module.as_deref().map(normalized)
                && !searched(&import.specifier, &module)
                && external.remove(&module)
            {
                loaded.push(module);
            }
        }
    }
    drop_imported(req, None, paths, loaded, external)?;
    Ok(())
}

/// Whether TypeScript reads an import of `specifier` that reaches `module` as a search of
/// `node_modules` (`isExternalLibraryImport`): a relative or rooted one is not, unless its path
/// passes through `node_modules`.
fn searched(specifier: &str, module: &Path) -> bool {
    let rest = (specifier.strip_prefix("..")).or_else(|| specifier.strip_prefix('.'));
    let relative = rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
        || Path::new(specifier).has_root();
    !relative || module.components().any(|c| c.as_os_str() == "node_modules")
}

#[cfg(test)]
mod tests;
