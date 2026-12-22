//! The Svelte linter's imports, resolved as TypeScript resolves them for a bundler: the nearest
//! `tsconfig.json`'s `paths`, a package's `imports` and `exports`, and a `.js` name of a `.ts`
//! file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use oxc_resolver::{ResolveOptions, Resolver, TsconfigDiscovery};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_svelte_lint::project::ResolveImport;

/// Lets the Svelte linter read the types the modules a document imports declare.
pub(crate) fn register(registry: &mut Registry) {
    rsvelte_svelte_lint::project::register_import_resolver(
        registry,
        Arc::new(TypeScriptImports::new()),
    );
}

struct TypeScriptImports(Resolver);

impl TypeScriptImports {
    fn new() -> Self {
        Self(Resolver::new(options()))
    }
}

/// How TypeScript resolves a module name for a bundler.
pub(crate) fn options() -> ResolveOptions {
    let strings = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
    ResolveOptions {
        tsconfig: Some(TsconfigDiscovery::Auto),
        extensions: strings(&[
            ".ts", ".tsx", ".mts", ".cts", ".d.ts", ".js", ".mjs", ".cjs",
        ]),
        extension_alias: vec![
            (".js".to_owned(), strings(&[".ts", ".tsx", ".d.ts", ".js"])),
            (".mjs".to_owned(), strings(&[".mts", ".mjs"])),
            (".cjs".to_owned(), strings(&[".cts", ".cjs"])),
        ],
        condition_names: strings(&["types", "import", "default"]),
        main_fields: strings(&["types", "typings", "module", "main"]),
        ..ResolveOptions::default()
    }
}

impl ResolveImport for TypeScriptImports {
    fn resolve(&self, importer: &Path, specifier: &str) -> Option<PathBuf> {
        // The resolver finds no `tsconfig.json` for a relative path, as a run names its files.
        let importer = std::path::absolute(importer).ok()?;
        Some(
            self.0
                .resolve_file(importer, specifier)
                .ok()?
                .into_path_buf(),
        )
    }
}
