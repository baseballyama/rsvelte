//! The places that import a file, which the official server answers under its own method,
//! outside the protocol, as TypeScript's file references.

use oxc_language_server::uri_utils::uri_to_file_path;
use tower_lsp_server::gen_lsp_types::{Location, Uri};
use tower_lsp_server::jsonrpc::Result;

use super::Svelte;
use super::workspace::{imports_modules, module_names, resolver};
use crate::release::language_server::convert;

/// The method the Svelte extension for VS Code asks to find the references of a file.
pub(super) const METHOD: &str = "$/getFileReferences";

impl Svelte {
    /// Each module name below the workspace folders that names the file `uri`, in a component
    /// or a script; `None` for a URI that names no file.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a method outside the protocol gets its parameters owned"
    )]
    pub(super) fn file_references(
        &self,
        uri: Uri,
    ) -> impl Future<Output = Result<Option<Vec<Location>>>> + Send {
        let references = uri_to_file_path(&uri).map(|target| {
            let resolver = resolver();
            let mut references = Vec::new();
            for source in self.sources(&imports_modules) {
                let lines = convert::lines(&source.text);
                for name in module_names(&source.path, &source.text) {
                    // A file, not its folder, finds the tsconfig whose paths name aliases.
                    let named = resolver.resolve_file(&source.path, name.text);
                    if named.is_ok_and(|named| named.path() == target.as_ref()) {
                        let range = convert::range(&lines, name.span);
                        references.push(Location::new(source.uri.clone(), range));
                    }
                }
            }
            references
        });
        std::future::ready(Ok(references))
    }
}
