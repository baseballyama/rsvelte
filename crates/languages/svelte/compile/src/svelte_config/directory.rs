//! Which file of a directory holds its Svelte configuration, as `@sveltejs/load-config` looks.

use std::path::{Path, PathBuf};

use super::{SvelteConfig, parse, parse_vite, vite};

const VITE_EXTENSIONS: [&str; 6] = ["js", "mjs", "ts", "cjs", "mts", "cts"];
const SVELTE_EXTENSIONS: [&str; 3] = ["js", "cjs", "mjs"];

/// The configuration of `directory`: the Svelte options its `vite.config.*` passes a plugin, else
/// its `svelte.config.js`, `.cjs` or `.mjs`, in those orders. `None` without either file.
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
        && let Some(config) = parse_vite(file, text, svelte.as_ref().map(|(_, text)| &**text))
    {
        return Some(Ok(config));
    }
    match svelte {
        Some((file, text)) => Some(parse(&text).map_err(|e| format!("{}: {e}", file.display()))),
        // Without the plugin the file configures no Svelte.
        None => vite.map(|(file, text)| {
            Ok(if vite::imports_plugin(&file, &text) {
                SvelteConfig::default()
            } else {
                SvelteConfig::missing()
            })
        }),
    }
}
