//! What the checker reads once the run knows the untyped imports: untyped projections of the
//! JavaScript TypeScript does not load, and texts whose imports reach an ambient module.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{Layer, Session};

use super::super::mapped::{self, normalized};
use super::super::shares::Modules;
use super::{
    CheckedImport, UntypedDocuments, UntypedImport, UntypedJavaScript, ambient, drop_imported,
    imports,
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

impl<'a> Rereading<'a> {
    /// The untyped imports of what `modules` say the documents read, and the store to read for
    /// them where `store` and `layer` did not say so before. Of `untyped`, those that an import of
    /// a typed document loads are dropped.
    ///
    /// # Errors
    /// The checker fails, or the store cannot be written.
    pub(in crate::check::run) fn read(
        &self,
        session: &mut Session,
        layer: &mut Layer,
        modules: &Modules,
        untyped: &mut UntypedDocuments,
        store: &Path,
    ) -> Result<(Vec<UntypedImport<'a>>, Option<PathBuf>), String> {
        let req = self.req;
        if untyped.kind != UntypedJavaScript::Unselected {
            drop_loaded(req, self.paths, modules, &mut untyped.external);
        }
        let mut found = imports(req, modules, untyped);
        let (overlay, probed) = (self.overlay, self.probed);
        let matched =
            ambient::take_matched(session, layer, overlay, probed, self.config, &mut found)?;
        let texts = ambient::texts(req, &matched);
        for (&file, texts) in &texts {
            let read = texts.source.as_ref().unwrap_or(&texts.projection);
            layer.files.insert(self.paths[file].clone(), read.clone());
        }
        let external = (&untyped.external, untyped.kind == UntypedJavaScript::All);
        let reread = mapped::untyped_store(
            req,
            self.root,
            self.paths,
            external,
            &texts,
            store.to_owned(),
        )?;
        let changed = reread != store || !texts.is_empty();
        Ok((found, changed.then_some(reread)))
    }
}

/// Drops from `external` each document an import of a typed document reaches other than by a
/// search of `node_modules`: TypeScript loads a JavaScript file such an import reaches, whatever
/// else reaches it, and svelte-check reads only that import's resolution, not its link.
fn drop_loaded(
    req: &CheckRequest<'_>,
    paths: &[PathBuf],
    modules: &[(usize, Vec<Option<PathBuf>>)],
    external: &mut HashSet<PathBuf>,
) {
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
    drop_imported(req, paths, loaded, external);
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
