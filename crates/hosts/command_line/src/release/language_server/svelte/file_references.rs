//! The places that import a file, which the official server answers under its own method,
//! outside the protocol, as TypeScript's file references.

use oxc_language_server::uri_utils::uri_to_file_path;
use tower_lsp_server::gen_lsp_types::Location;
use tower_lsp_server::jsonrpc::Result;

use super::Svelte;
use crate::release::language_server::convert;
use crate::release::language_server::rpc::OneUri;
use crate::release::language_server::workspace::{imports_modules, references_of};

/// The method the Svelte extension for VS Code asks to find the references of a file.
pub(super) const METHOD: &str = "$/getFileReferences";

impl Svelte {
    /// Each module name below the workspace folders that names the file of `asked`, in a component
    /// or a script; `None` for a URI that names no file.
    pub(super) fn file_references(
        &self,
        asked: OneUri,
    ) -> impl Future<Output = Result<Option<Vec<Location>>>> + Send {
        let references = uri_to_file_path(&asked.into_uri()).map(|target| {
            let sources = self.sources(&imports_modules);
            (references_of(&target, &sources).into_iter())
                .map(|(source, name)| {
                    let range = convert::range(&convert::lines(&source.text), name.span);
                    Location::new(source.uri.clone(), range)
                })
                .collect()
        });
        std::future::ready(Ok(references))
    }
}
