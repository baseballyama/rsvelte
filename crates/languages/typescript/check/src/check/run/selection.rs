//! The project the tsconfig selects, components included. The overlay's roots are its roots and
//! the documents no import of it reaches: a document only an import reaches stays out of them,
//! since TypeScript reads a root as the project's own, never as a library's file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_typescript_api::{Project, Session};

use super::MAPPER_PACKAGE;
use super::mapped::write_files;
use super::package_imports::WriteOptions;
use crate::check::CheckRequest;

const CONFIG: &str = ".rsvelte.selection.json";

/// The files of the selection's project that only an import reaches, and of the documents among
/// them that the run asks about, those a search of `node_modules` found.
#[derive(Default)]
pub(super) struct Selected {
    pub(super) reached: HashSet<PathBuf>,
    pub(super) external: HashSet<PathBuf>,
}

/// The tsconfig of a project that extends the project's `base`, in its directory `root`, with the
/// content mappers of `req` only, so that its root files are those the tsconfig selects,
/// components included; or with the `given` root files and options over its own.
pub(super) fn config(
    req: &CheckRequest<'_>,
    root: &Path,
    base: &Path,
    store: &Path,
    given: Option<(&[PathBuf], WriteOptions<'_>)>,
) -> (PathBuf, String) {
    let mut config = StructuredDataWriter::new(true);
    config
        .begin_object()
        .key("extends")
        .write_string(&rsvelte_kernel::source::paths::typescript(base))
        .key("compilerOptions")
        .begin_object()
        .key("noEmit")
        .write_boolean(true);
    if let Some((_, options)) = given {
        options(&mut config);
    }
    config.end_object();
    req.write_mapper_config(&mut config, MAPPER_PACKAGE, store);
    if let Some((files, _)) = given {
        write_files(&mut config, files);
    }
    config.end_object();
    (root.join(CONFIG), config.finish())
}

/// The files of `program`, the program of `project`, that are none of its roots.
pub(super) fn reached(project: &Project, program: &[PathBuf]) -> HashSet<PathBuf> {
    let roots: HashSet<&Path> = project.root_files.iter().map(PathBuf::as_path).collect();
    (program.iter())
        .filter(|file| !roots.contains(file.as_path()))
        .cloned()
        .collect()
}

/// Those of `asked` that `project` holds because a search of `node_modules` found them.
pub(super) fn searched<'p>(
    session: &mut Session,
    project: &Project,
    asked: impl Iterator<Item = &'p PathBuf>,
) -> Result<HashSet<PathBuf>, String> {
    let mut found = HashSet::new();
    for path in asked {
        if session.from_external_library(project, path)? == Some(true) {
            found.insert(path.clone());
        }
    }
    Ok(found)
}
