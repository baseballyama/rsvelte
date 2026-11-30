//! The facts about a document's project that a host with a file system finds next to it, as
//! `svelte-eslint-parser` and `eslint-plugin-svelte` find them.
//!
//! Each `package.json` and `svelte.config.js` is a [`FileFact`] of its own path, so a run reads
//! and parses it once for all the documents below it, and a host that invalidates the path drops
//! it alone.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rsvelte_kernel::computation::database::Facet;
use rsvelte_kernel::computation::file_facts::{FileFact, FileFacts};
use rsvelte_kernel::computation::registry::Registry;

use crate::SvelteConfig;

mod disk;
mod package;

#[cfg(test)]
mod tests;

pub(crate) use disk::{PostcssConfigurationOnDisk, SameNamedFileOnDisk};
use package::Package;

/// The document's `svelte.config.js`, as `svelte-eslint-parser` finds it, or why it cannot be
/// read. The host loads it ([`register_file_system`] from the files).
#[derive(Debug)]
pub struct SvelteConfiguration;

impl Facet for SvelteConfiguration {
    type Output = Result<SvelteConfig, String>;

    const NAME: &'static str = "svelte.lint.svelte_config";
}

/// Where the document is in its `SvelteKit` project, as `eslint-plugin-svelte` finds it from the
/// `package.json` files above it. The host answers it
/// ([`register_file_system`] from the files).
#[derive(Debug)]
pub struct SvelteKit;

impl Facet for SvelteKit {
    type Output = SvelteKitProject;

    const NAME: &'static str = "svelte.lint.svelte_kit";
}

/// The on-disk name of the file a component or a runes module shares its name with.
///
/// `Foo.svelte` and `Foo.svelte.ts` share one. A host that has its own view of the files can
/// provide it; without a provider, `SameNamedFileOnDisk` reads the process's file system. Only
/// `svelte/no-conflicting-module-names` asks.
#[derive(Debug)]
pub struct SameNamedFile;

impl Facet for SameNamedFile {
    type Output = Option<String>;

    const NAME: &'static str = "svelte.lint.same_named_file";
}

/// Whether upstream finds a `PostCSS` configuration to transform a style in `postcss` with.
///
/// Without one it compiles the component without that style. A host that knows its working
/// directory can provide it; without a provider, `PostcssConfigurationOnDisk` searches as
/// `postcss-load-config` does. Only the rules that compile the component ask.
#[derive(Debug)]
pub struct PostcssConfiguration;

impl Facet for PostcssConfiguration {
    type Output = bool;

    const NAME: &'static str = "svelte.lint.postcss_configuration";
}

/// Resolves an import to the file it names, as TypeScript resolves it, for a host that has files.
pub trait ResolveImport: Send + Sync {
    /// The file `specifier` names when the file `importer` imports it.
    fn resolve(&self, importer: &Path, specifier: &str) -> Option<PathBuf>;
}

/// The host's [`ResolveImport`], which rules ask to read a type an imported module declares.
/// Without one, a rule reads only the document.
#[derive(Debug)]
pub struct ImportResolver;

impl Facet for ImportResolver {
    type Output = Arc<dyn ResolveImport>;

    const NAME: &'static str = "svelte.lint.import_resolver";
}

/// Answers [`ImportResolver`] with `resolver` for each document that is a file.
pub fn register_import_resolver(registry: &mut Registry, resolver: Arc<dyn ResolveImport>) {
    registry.provide::<ImportResolver>(
        "svelte.lint.import_resolver",
        |document| document.file.is_some(),
        move |_| Arc::clone(&resolver),
    );
}

/// What `eslint-plugin-svelte` knows of the `SvelteKit` project a document is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SvelteKitProject {
    /// `@sveltejs/kit`'s version as upstream names it, `1.0.0-next` or a major version; `None`
    /// outside a `SvelteKit` project.
    pub version: Option<String>,
    pub location: Location,
}

/// Where a document is, for telling route files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// The document's path from the directory of the nearest `package.json`, `/`-separated.
    InProject(String),
    /// No `package.json` is above the document, so it is no route file.
    NoProject,
    /// There are no files, so a route file is known by its name alone, as upstream does in a
    /// browser.
    NameOnly,
}

/// Answers [`SvelteConfiguration`] and [`SvelteKit`] from the files around each document. Each
/// answer is read when a rule first asks for it.
pub fn register_file_system(registry: &mut Registry) {
    // A document with a name only is in no project: upstream looks it up from the current
    // directory, which would make its findings depend on where the host runs.
    registry.provide::<SvelteConfiguration>(
        "svelte.lint.file_system",
        |_| true,
        |context| {
            context.document.file.as_ref().map_or_else(
                || Ok(SvelteConfig::default()),
                |file| svelte_config_near(context.files(), file),
            )
        },
    );
    registry.provide::<SvelteKit>(
        "svelte.lint.file_system",
        |_| true,
        |context| {
            context.document.file.as_ref().map_or(
                SvelteKitProject {
                    version: None,
                    location: Location::NoProject,
                },
                |file| svelte_kit_project(context.files(), file),
            )
        },
    );
}

/// Answers [`SvelteConfiguration`] and [`SvelteKit`] for a host without files: no
/// `svelte.config.js`, and a Kit 2 project whose route files are known by name, as upstream takes
/// a page to be.
pub(crate) fn register_without_files(registry: &mut Registry) {
    registry.provide::<SvelteConfiguration>(
        "svelte.lint.without_files",
        |_| true,
        |_| Ok(SvelteConfig::default()),
    );
    registry.provide::<SvelteKit>(
        "svelte.lint.without_files",
        |_| true,
        |_| SvelteKitProject {
            version: Some("2".to_owned()),
            location: Location::NameOnly,
        },
    );
}

/// A `package.json`, when it holds a JSON object (`readPackageJson`).
struct PackageJson;

impl FileFact for PackageJson {
    type Output = Option<Package>;

    const NAME: &'static str = "svelte.lint.package_json";

    fn read(path: &Path) -> Option<Package> {
        Package::read(path)
    }
}

/// The version of the `@sveltejs/kit` installed in a directory: `None` when it is no directory,
/// and `Some(None)` when its version is not one upstream knows.
struct InstalledKit;

impl FileFact for InstalledKit {
    type Output = Option<Option<String>>;

    const NAME: &'static str = "svelte.lint.installed_kit";

    fn read(path: &Path) -> Option<Option<String>> {
        path.is_dir().then(|| {
            Package::read(&path.join("package.json"))?
                .version
                .as_deref()
                .and_then(package::kit_version)
        })
    }
}

/// A `svelte.config.js`, statically evaluated; `None` when it is no file.
struct SvelteConfigFile;

impl FileFact for SvelteConfigFile {
    type Output = Option<Result<SvelteConfig, String>>;

    const NAME: &'static str = "svelte.lint.svelte_config_file";

    fn read(path: &Path) -> Self::Output {
        if !path.is_file() {
            return None;
        }
        Some(
            std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|source| crate::svelte_config::parse(&source))
                .map_err(|e| format!("{}: {e}", path.display())),
        )
    }
}

/// The project of the nearest `package.json` above the document (`getProjectRootDir`), with the
/// version of `SvelteKit` it uses (`getSvelteKitVersion`).
///
/// # Panics
///
/// Never: the project's directory is an ancestor of the document.
#[must_use]
pub fn svelte_kit_project(files: &FileFacts, document: &Path) -> SvelteKitProject {
    let file = absolute(document);
    let package = |directory: &Path| files.get::<PackageJson>(&directory.join("package.json"));
    let mut directories = file.ancestors().skip(1);
    let nearest = directories.by_ref().find_map(|directory| {
        let package = package(directory);
        package.is_some().then_some((directory, package))
    });
    let location = nearest.as_ref().map_or(Location::NoProject, |&(root, _)| {
        let relative = file.strip_prefix(root).expect("an ancestor of the file");
        Location::InProject(
            relative
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
        )
    });
    let installed = || {
        file.ancestors()
            .skip(1)
            .find_map(|directory| {
                (*files.get::<InstalledKit>(&directory.join("node_modules/@sveltejs/kit"))).clone()
            })
            .flatten()
    };
    let declared = || {
        let nearest = nearest.as_ref()?.1.as_ref().as_ref()?;
        // Upstream's own tests run without SvelteKit installed, so its package counts as Kit 2.
        if nearest.is_eslint_plugin_svelte {
            return Some("2".to_owned());
        }
        nearest.kit.clone().or_else(|| {
            directories.find_map(|directory| package(directory).as_ref().as_ref()?.kit.clone())
        })
    };
    SvelteKitProject {
        version: installed().or_else(declared),
        location,
    }
}

/// The nearest `svelte.config.js` above the document, statically evaluated
/// (`resolveSvelteConfig`); the default without one.
///
/// # Errors
///
/// The file cannot be read or does not parse.
pub fn svelte_config_near(files: &FileFacts, document: &Path) -> Result<SvelteConfig, String> {
    // Upstream stops before the file system's root.
    absolute(document)
        .ancestors()
        .skip(1)
        .filter(|directory| directory.parent().is_some())
        .find_map(|directory| {
            (*files.get::<SvelteConfigFile>(&directory.join("svelte.config.js"))).clone()
        })
        .unwrap_or_else(|| Ok(SvelteConfig::default()))
}

/// The document's file as `ESLint` names it (`path.resolve`): absolute, from the current
/// directory, without `.` or `..`.
fn absolute(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            _ => out.push(component),
        }
    }
    out
}
