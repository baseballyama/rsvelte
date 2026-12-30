//! Which file of a directory holds its Svelte configuration, as `@sveltejs/load-config` looks.

use std::path::{Component, Path, PathBuf};

use rsvelte_kernel::computation::file_facts::{FileFact, FileFacts};

use super::{SvelteConfig, parse_file, parse_vite, vite};

const VITE_EXTENSIONS: [&str; 6] = ["js", "mjs", "ts", "cjs", "mts", "cts"];
const SVELTE_EXTENSIONS: [&str; 5] = ["js", "cjs", "mjs", "ts", "mts"];

/// The configuration of a directory on disk ([`in_directory`]), evaluated once for all the
/// documents below it.
#[derive(Debug)]
pub struct DirectoryConfig;

impl FileFact for DirectoryConfig {
    type Output = Option<Result<SvelteConfig, String>>;

    const NAME: &'static str = "svelte.compile.svelte_config";

    fn read(path: &Path) -> Self::Output {
        in_directory(path, |file| std::fs::read_to_string(file).ok())
    }
}

/// The configuration nearest above the document `file`, read without running it.
#[must_use]
pub fn near(files: &FileFacts, file: &Path) -> Option<Result<SvelteConfig, String>> {
    (absolute(file).ancestors().skip(1))
        .find_map(|directory| (*files.get::<DirectoryConfig>(directory)).clone())
}

/// The document's file as `ESLint` names it (`path.resolve`): absolute, from the current
/// directory, without `.` or `..`.
#[must_use]
pub fn absolute(path: &Path) -> PathBuf {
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

/// The configuration of `directory`: the Svelte options its `vite.config.*` passes a plugin, else
/// its `svelte.config.js`, `.cjs`, `.mjs`, `.ts` or `.mts`, in those orders.
///
/// `None` without either file, or where the `vite.config.*` has no such plugin and so configures no
/// Svelte.
///
/// `source` reads a file, `None` when it is none. A `svelte.config.*` that does not parse is an
/// error, which names the file, unless the `vite.config.*` gives the options.
#[must_use]
pub fn in_directory(
    directory: &Path,
    source: impl Fn(&Path) -> Option<String>,
) -> Option<Result<SvelteConfig, String>> {
    let first = |name: &str, extensions: &[&str]| {
        (extensions.iter()).find_map(|extension| {
            let file = directory.join(format!("{name}.{extension}"));
            source(&file).map(|text| (file, text))
        })
    };
    let vite = first("vite.config", &VITE_EXTENSIONS);
    let svelte: Option<(PathBuf, String)> = first("svelte.config", &SVELTE_EXTENSIONS);
    if let Some((file, text)) = &vite
        && let Some(config) = parse_vite(
            file,
            text,
            svelte.as_ref().map(|(file, text)| (&**file, &**text)),
        )
    {
        return Some(Ok(config));
    }
    match svelte {
        Some((file, text)) => {
            Some(parse_file(&file, &text).map_err(|e| format!("{}: {e}", file.display())))
        }
        None => (vite.filter(|(file, text)| vite::may_have_plugin(file, text)))
            .map(|_| Ok(SvelteConfig::default())),
    }
}
