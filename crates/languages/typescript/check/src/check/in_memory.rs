//! A check of files held in memory, whose checker the caller runs: a browser starts no process, and
//! runs TypeScript as a WebAssembly module.
//!
//! The checker reads the projection of `App.svelte` as `App.svelte.ts`, which an import of
//! `./App.svelte` reaches without a content mapper, and its findings are mapped back here.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Part, TaskOutput};
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};
use rsvelte_typescript_api::Diagnostic;

use super::run::located;
use super::{Check, Documents, Prepared, Report, StandInPart, TypeScriptEnv, write_findings};
use crate::TASK;

/// The project's directory.
const ROOT: &str = "/";
/// The directory of the declarations a language adds.
const ADDED: &str = "/.rsvelte";

/// What the checker reads, and what its findings are mapped back with.
#[derive(Debug)]
pub struct InMemory {
    prepared: Vec<Prepared>,
    /// The document of each of `prepared`, by its place among the given ones.
    places: Vec<usize>,
    outputs: Vec<TaskOutput>,
    /// The file the checker reads each of `prepared` as.
    checked: Vec<PathBuf>,
    files: Vec<(PathBuf, String)>,
}

impl InMemory {
    /// The tsconfig the checker checks: `tsc -p /.rsvelte.tsconfig.json`.
    pub const TSCONFIG: &'static str = "/.rsvelte.tsconfig.json";

    /// Prepares `documents`, whose paths are absolute, with what `env` adds to the project. The
    /// check extends `/tsconfig.json` where `has_tsconfig`.
    ///
    /// # Errors
    ///
    /// A component and a script that the checker would read as one file.
    pub fn new(
        registry: &Registry,
        documents: &[Document],
        env: &TypeScriptEnv,
        has_tsconfig: bool,
    ) -> Result<Self, String> {
        let check = Check {
            identifier: TASK,
            documents: Documents::WithTypeScriptView,
            tsc: None,
            stand_in: None,
            imported: None,
            languages: true,
        };
        let mut memory = Self {
            prepared: Vec::new(),
            places: Vec::new(),
            outputs: Vec::new(),
            checked: Vec::new(),
            files: Vec::new(),
        };
        let paths: HashSet<&str> = documents.iter().map(|d| d.path.as_str()).collect();
        let mut roots = Vec::new();
        for (place, document) in documents.iter().enumerate() {
            // An import of `./App.svelte` reaches either.
            if let Some(module) = [".ts", ".js"]
                .map(|extension| format!("{}{extension}", document.path))
                .iter()
                .find(|module| paths.contains(module.as_str()))
            {
                return Err(format!(
                    "{} and {module} cannot be checked together",
                    document.path
                ));
            }
            let context = DocumentContext::new(document, registry.artifacts());
            let mut output = TaskOutput::default();
            let part = check.part(&context, &mut output, true, || Some(PathBuf::from(ROOT)));
            memory.outputs.push(output);
            let Some(part) = part else { continue };
            roots.push(memory.add(place, document, part));
        }
        for (name, text) in &env.declarations {
            let file = Path::new(ADDED).join(name);
            roots.push(file.clone());
            memory.files.push((file, (*text).to_owned()));
        }
        roots.extend(env.include.iter().cloned());
        memory.files.extend(env.replaced.iter().cloned());
        let config = tsconfig(&roots, has_tsconfig);
        memory.files.push((Self::TSCONFIG.into(), config));
        Ok(memory)
    }

    /// Adds what the checker reads for the document at `place`, and returns its file.
    fn add(&mut self, place: usize, document: &Document, part: Part) -> PathBuf {
        match part.downcast::<Prepared>() {
            Ok(prepared) => {
                let script = rsvelte_typescript_tree::matches(document);
                let suffix = if script {
                    ""
                } else {
                    prepared.document.extension
                };
                let file = PathBuf::from(format!("{}{suffix}", document.path));
                self.checked.push(file.clone());
                (self.files).push((file.clone(), prepared.document.projection.out.clone()));
                self.places.push(place);
                self.prepared.push(*prepared);
                file
            }
            Err(part) => {
                let part = (part.downcast::<StandInPart>()).expect("parts are this task's");
                let file = PathBuf::from(format!("{}.ts", document.path));
                self.files.push((file.clone(), part.stand_in.text));
                file
            }
        }
    }

    /// The files the checker reads over the project's own, by absolute path.
    #[must_use]
    pub fn files(&self) -> &[(PathBuf, String)] {
        &self.files
    }

    /// What the check reports in each of the documents, given what the checker reported.
    ///
    /// # Errors
    ///
    /// The checker reported an error outside the documents, such as one of the tsconfig.
    pub fn finish(mut self, reported: &[Diagnostic]) -> Result<Vec<TaskOutput>, String> {
        let index: HashMap<&Path, usize> = (self.checked.iter().enumerate())
            .map(|(place, file)| (file.as_path(), place))
            .collect();
        let lines: Vec<LineIndex> = (self.prepared.iter())
            .map(|d| LineIndex::with_breaks(&d.document.projection.out, LineBreaks::Ecmascript))
            .collect();
        let diagnostics = (reported.iter())
            .filter(|diagnostic| diagnostic.is_error() && !in_declarations(diagnostic, &index))
            .map(|diagnostic| {
                // `tsc` does not say which findings its parser made; its codes do.
                let syntactic = diagnostic.code < 2000 || (17000..18000).contains(&diagnostic.code);
                located(diagnostic, &index, &lines, syntactic).ok_or_else(|| {
                    let file = (diagnostic.file_name.as_ref())
                        .map_or_else(String::new, |file| format!("{}: ", file.display()));
                    let message = diagnostic.flattened_message();
                    format!("{file}error TS{}: {message}", diagnostic.code)
                })
            })
            .collect::<Result<_, _>>()?;
        let report = Report {
            diagnostics,
            unloaded: vec![false; self.prepared.len()],
            root: ROOT.into(),
        };
        let mut places = self.places.iter().copied().peekable();
        let outputs = (self.outputs.iter_mut().enumerate())
            .filter_map(|(place, output)| places.next_if_eq(&place).map(|_| output))
            .collect();
        write_findings(&self.prepared, outputs, report);
        Ok(self.outputs)
    }
}

/// Whether the error is in a declaration file that is no document: a package's, or one a language
/// adds. A check that asks the checker of each document does not hear of those.
fn in_declarations(diagnostic: &Diagnostic, documents: &HashMap<&Path, usize>) -> bool {
    diagnostic.file_name.as_deref().is_some_and(|file| {
        !documents.contains_key(file) && file.extension().is_some_and(|extension| extension == "ts")
    })
}

/// The tsconfig over the project's `/tsconfig.json`, or with the options of a new Svelte project.
fn tsconfig(roots: &[PathBuf], extends: bool) -> String {
    let mut w = StructuredDataWriter::new(true);
    w.begin_object();
    if extends {
        w.key("extends").write_string("./tsconfig.json");
    }
    w.key("compilerOptions").begin_object();
    if !extends {
        for (option, value) in [
            ("target", "esnext"),
            ("module", "esnext"),
            ("moduleResolution", "bundler"),
        ] {
            w.key(option).write_string(value);
        }
        for option in ["strict", "skipLibCheck", "allowImportingTsExtensions"] {
            w.key(option).write_boolean(true);
        }
        w.key("types").begin_array().end_array();
    }
    // A component without TypeScript is a JavaScript file here.
    w.key("allowJs").write_boolean(true);
    w.key("noEmit").write_boolean(true).end_object();
    w.key("files").begin_array();
    for root in roots {
        w.write_string(&root.to_string_lossy());
    }
    w.end_array().end_object();
    w.finish()
}

#[cfg(test)]
mod tests;
