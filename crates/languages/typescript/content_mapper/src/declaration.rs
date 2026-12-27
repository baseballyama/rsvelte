//! A component that an import reads by the declaration beside it.

use std::path::{Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;

/// The declaration beside the component at `path`: `C.d.svelte.ts`, which TypeScript looks for
/// first, else `C.svelte.d.ts`.
#[must_use]
pub fn declaration_beside(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let (stem, extension) = name.rsplit_once('.')?;
    [format!("{stem}.d.{extension}.ts"), format!("{name}.d.ts")]
        .iter()
        .map(|declaration| path.with_file_name(declaration))
        .find(|declaration| declaration.is_file())
}

/// Writes the projection of the component that exports what `declaration`, beside it, declares.
/// Both files then have one declaration of each type, however an import reaches it.
pub(crate) fn write_exports(declaration: &Path, output: &mut StructuredDataWriter) {
    let name = declaration
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let mut module = StructuredDataWriter::new(false);
    module.write_string(&format!("./{name}"));
    let module = module.finish();
    output
        .begin_object()
        .key("extension")
        .write_string(".ts")
        .key("text")
        .write_string(&format!(
            "export * from {module};\nexport {{ default }} from {module};\n"
        ))
        .key("mappings")
        .begin_array()
        .end_array()
        .end_object();
}
