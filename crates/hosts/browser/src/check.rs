//! `checkFiles()` of `@rsvelte/rsvelte/check-files`: the type check of a project held in memory.
//!
//! JavaScript runs the checker between [`FilesCheck::new`] and [`FilesCheck::finish`].

use std::collections::BTreeMap;
use std::path::Path;

use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::document::Document;
use rsvelte_typescript_api::Diagnostic;
use rsvelte_typescript_check::{InMemory, write_report};
use wasm_bindgen::prelude::*;

const SVELTE_TYPES: &str = "/node_modules/svelte/types/index.d.ts";

/// One check of a project's files.
#[wasm_bindgen]
#[derive(Debug)]
pub struct FilesCheck {
    documents: Vec<Document>,
    check: InMemory,
}

#[wasm_bindgen]
impl FilesCheck {
    /// The check of `files`, a JSON object of texts by absolute path: the project's own, its
    /// `/tsconfig.json` if it has one, and the declarations of its packages in `/node_modules`.
    ///
    /// # Errors
    /// `files` does not hold svelte's types, a file is too large, or two are read as one.
    #[wasm_bindgen(constructor)]
    pub fn new(files: &str) -> Result<Self, JsError> {
        let mut files: BTreeMap<String, String> = serde_json::from_str(files)?;
        let types = (files.remove(SVELTE_TYPES))
            .ok_or_else(|| JsError::new(&format!("the files hold no {SVELTE_TYPES}")))?;
        let has_tsconfig = files.contains_key("/tsconfig.json");
        let mut registry = Registry::new();
        rsvelte_typescript_check::register(&mut registry);
        let env = rsvelte_svelte_check::register_in_memory(&mut registry, types);
        let mut documents = Vec::new();
        for (path, text) in files {
            if path.contains("/node_modules/") {
                continue;
            }
            let document =
                Document::new(path, text).map_err(|error| JsError::new(&format!("{error:?}")))?;
            if rsvelte_svelte_syntax::matches(&document)
                || rsvelte_typescript_tree::matches(&document)
            {
                documents.push(document);
            }
        }
        let check = InMemory::new(&registry, &documents, &env, has_tsconfig)
            .map_err(|error| JsError::new(&error))?;
        Ok(Self { documents, check })
    }

    /// The tsconfig the checker checks.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn tsconfig(&self) -> String {
        InMemory::TSCONFIG.to_owned()
    }

    /// The files the checker reads over the given ones, as a JSON object of texts by path.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn files(&self) -> String {
        let mut json = StructuredDataWriter::new(false);
        json.begin_object();
        for (path, text) in self.check.files() {
            json.key(&path.to_string_lossy()).write_string(text);
        }
        json.end_object();
        json.finish()
    }

    /// What the check reports in each file, as a JSON object of findings by path, given the
    /// checker's `diagnostics` as JSON.
    ///
    /// # Errors
    /// The checker reported an error outside the files, such as one of the tsconfig.
    pub fn finish(self, diagnostics: &str) -> Result<String, JsError> {
        let diagnostics: Vec<Diagnostic> = serde_json::from_str(diagnostics)?;
        let outputs = (self.check.finish(&diagnostics)).map_err(|error| JsError::new(&error))?;
        let mut json = StructuredDataWriter::new(false);
        json.begin_object();
        for (document, output) in self.documents.iter().zip(&outputs) {
            // A diagnostic says why the document could not be checked.
            let found = (output.diagnostics.iter())
                .chain(output.findings.iter().map(|finding| &finding.diagnostic));
            json.key(&document.path);
            write_report(&mut json, Path::new(&document.path), &document.text, found);
        }
        json.end_object();
        Ok(json.finish())
    }
}
