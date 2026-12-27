//! Components whose imports read the declaration beside them, such as `C.svelte.d.ts`. The mapper
//! serves that declaration at the component's own path, so where the tsconfig selects the
//! component, the checker reads its source at a path that no import names.

use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{Layer, Project, Session};

const PREFIX: &str = ".rsvelte.";

/// Where the checker reads the source of the component at `path`.
pub(super) fn source_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{PREFIX}{name}"))
}

/// Whether `path` is a [`source_path`].
pub(super) fn is_source(path: &Path) -> bool {
    (path.file_name()).is_some_and(|name| name.to_string_lossy().starts_with(PREFIX))
}

/// `message` with each [`source_path`] in it as the path of its component.
pub(super) fn own_paths(message: String) -> String {
    let source = format!("/{PREFIX}");
    if message.contains(&source) {
        message.replace(&source, "/")
    } else {
        message
    }
}

/// Opens `configs` in one snapshot. Where the project of the first selects components that
/// `declared` says their imports read by declaration, it opens them again with the sources of
/// those as roots too, so the project holds what only they import; `with_files` gives the text of
/// the first config with these root files.
pub(super) fn open(
    session: &mut Session,
    configs: &[&Path],
    layer: &mut Layer,
    declared: &dyn Fn(&Path) -> bool,
    with_files: &dyn Fn(&[PathBuf]) -> String,
) -> Result<Vec<Project>, String> {
    let projects = session.open(configs, layer)?;
    let Some(project) = projects.first() else {
        return Ok(projects);
    };
    let mut roots = project.root_files.clone();
    for path in project.root_files.iter().filter(|path| declared(path)) {
        let source = source_path(path);
        if !layer.files.contains_key(&source) {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&bytes);
            // The checker reads a file of the disk without its byte order mark.
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            layer.files.insert(source.clone(), text.to_owned());
        }
        roots.push(source);
    }
    if roots.len() == project.root_files.len() {
        return Ok(projects);
    }
    layer
        .files
        .insert(configs[0].to_owned(), with_files(&roots));
    let again = session.open(configs, layer)?;
    session.release(project.snapshot)?;
    Ok(again)
}
