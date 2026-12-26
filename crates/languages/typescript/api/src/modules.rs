//! The modules that imports name.

use std::path::{Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;
use serde::Deserialize;

use super::{Project, ProjectId, Session};

/// TypeScript's `SymbolFlags.ValueModule`.
const VALUE_MODULE: u32 = 1 << 9;

#[derive(Deserialize)]
struct SymbolResponse {
    name: String,
    flags: u32,
    /// `index.kind.#file.path`, the path with the case the checker compares by.
    #[serde(rename = "valueDeclaration")]
    declaration: Option<String>,
}

impl SymbolResponse {
    /// The file of a source file's symbol, or the pattern of an ambient module's.
    fn module(&self) -> Option<PathBuf> {
        if self.flags & VALUE_MODULE == 0 {
            return None;
        }
        let name = self.name.strip_prefix('"')?.strip_suffix('"')?;
        // The name of a file's symbol leaves out its script extension, so `x.svelte.d.ts` and
        // `x.svelte` have one name; the path of its declaration does not.
        let declared = (self.declaration.as_deref())
            .and_then(|handle| handle.splitn(4, '.').nth(3))
            .map(str::to_lowercase);
        let extension = declared
            .as_deref()
            .and_then(|path| path.strip_prefix(&name.to_lowercase()))
            .unwrap_or_default();
        Some(PathBuf::from(format!("{name}{extension}")))
    }
}

impl Session {
    /// The module each of `positions` in `file` names, by its file name, such as the module an
    /// import's specifier resolves to; `None` where the position names no module. Positions are
    /// in UTF-16 code units.
    ///
    /// # Errors
    /// The checker fails or answers in an unknown shape.
    pub fn modules_at(
        &mut self,
        project: &Project,
        file: &Path,
        positions: &[u32],
    ) -> Result<Vec<Option<PathBuf>>, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(project.snapshot)
            .key("project");
        match &project.id {
            ProjectId::Handle(handle) => w.write_number(*handle),
            ProjectId::Id(id) => w.write_string(id),
        };
        w.key("file").write_string(&paths::typescript(file));
        w.key("positions").begin_array();
        for &position in positions {
            w.write_number(position);
        }
        w.end_array().end_object();
        let method = "getSymbolsAtPositions";
        let response = self.request(method, w.finish().as_bytes())?;
        let symbols: Vec<Option<SymbolResponse>> = self.decode(method, &response)?;
        Ok(symbols
            .iter()
            .map(|symbol| symbol.as_ref().and_then(SymbolResponse::module))
            .collect())
    }
}

#[cfg(test)]
mod tests;
