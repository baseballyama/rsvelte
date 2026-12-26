//! The content mapper a language's check runs.

use std::path::{Path, PathBuf};

use rsvelte_plugin_interface::{Settings, program_path};

/// The content mapper rsvelte ships, which projects the documents of every language it checks.
/// One check runs one mapper, whatever languages its documents are in.
const MAPPER: &str = "rsvelte-content-mapper";

/// The program `named`, looked up as a type checker is; without one, [`MAPPER`] among the
/// programs a release installs with the host, else looked up as a type checker is.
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
mod tests {
    use super::*;

    #[test]
    fn the_mapper_is_found_among_the_programs_the_host_names() {
        let programs =
            std::env::temp_dir().join(format!("rsvelte-programs-{}", std::process::id()));
        std::fs::create_dir_all(&programs).expect("a scratch directory");
        let mapper = programs
            .join(MAPPER)
            .with_extension(std::env::consts::EXE_EXTENSION);
        assert_eq!(installed_mapper(Some(&programs)), None, "not installed yet");
        std::fs::write(&mapper, "").expect("write the mapper");
        assert_eq!(installed_mapper(Some(&programs)), Some(mapper));
        assert_eq!(installed_mapper(None), None, "a host without programs");
        std::fs::remove_dir_all(&programs).expect("remove the scratch directory");
    }
}
