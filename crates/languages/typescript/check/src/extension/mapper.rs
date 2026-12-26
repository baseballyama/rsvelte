//! The content mapper a language's check runs.

use std::path::{Path, PathBuf};

use rsvelte_plugin_interface::{Settings, program_path};

/// The content mapper rsvelte ships, which projects the documents of every language it checks.
/// One check runs one mapper, whatever languages its documents are in.
const MAPPER: &str = "rsvelte-content-mapper";

/// The program `named`, looked up as a type checker is; without one, `rsvelte-content-mapper`
/// among the programs a release installs with the host, else looked up as a type checker is.
///
/// # Errors
///
/// The program cannot be found.
pub fn content_mapper(
    settings: &Settings,
    named: Option<&str>,
    base: &Path,
) -> std::io::Result<PathBuf> {
    named.map_or_else(
        || installed_mapper(settings.programs()).map_or_else(|| program_path(MAPPER, base), Ok),
        |mapper| program_path(mapper, base),
    )
}

/// [`MAPPER`] among the programs a release installs with the host.
fn installed_mapper(programs: Option<&Path>) -> Option<PathBuf> {
    let mapper = programs?
        .join(MAPPER)
        .with_extension(std::env::consts::EXE_EXTENSION);
    mapper.is_file().then_some(mapper)
}

#[cfg(test)]
mod tests;
