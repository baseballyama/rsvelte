use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use serde::Deserialize;

use crate::declaration::{declaration_beside, write_exports};

/// `contentMappers[].options`, which the checker's host wrote.
#[derive(Deserialize)]
struct Options {
    /// The store the host wrote before it opened the project.
    projections: Option<String>,
    /// The extensions, such as `.svelte`, of the components an import reads by the declaration
    /// beside them.
    #[serde(default)]
    declared: Vec<String>,
    /// The declaration files that each projection outside the store reads its helpers from.
    #[serde(default)]
    references: Vec<String>,
}

/// What the options of a project name.
struct Named {
    store: Option<Store>,
    declared: Vec<String>,
    /// The `references`, as a projection names them.
    header: String,
}

impl Named {
    fn read(raw: &str) -> Result<Self, String> {
        let options: Options = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let read = |path: String| -> Result<Store, String> {
            let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())
        };
        let mut header = String::new();
        for path in &options.references {
            writeln!(header, "/// <reference path=\"{path}\" />").map_err(|e| e.to_string())?;
        }
        Ok(Self {
            store: options.projections.map(read).transpose()?,
            declared: options.declared,
            header,
        })
    }

    /// The declaration an import of `file` reads in its place.
    fn declaration(&self, file: &str) -> Option<PathBuf> {
        (self.declared.iter())
            .any(|extension| file.ends_with(extension.as_str()))
            .then(|| declaration_beside(Path::new(file)))?
    }
}

/// Every projection of one check, by the file name the checker reads.
#[derive(Deserialize)]
struct Store {
    files: HashMap<String, Projection>,
    /// The files without a projection whose imports read as untyped JavaScript.
    #[serde(default)]
    untyped: HashSet<String>,
}

#[derive(Deserialize)]
struct Projection {
    source: String,
    text: String,
    extension: String,
    mappings: Vec<[u32; 5]>,
}

/// # Errors
/// Returns protocol, input, or projection validation errors.
pub fn serve_precomputed() -> Result<(), Box<dyn std::error::Error>> {
    serve_precomputed_or(|_, _| Err("no projection for the file".to_owned()))
}

/// Serves the store's projection of a file it holds, and `missing`'s of any other.
///
/// Another file is a component the checker found in a package, or any file of a project without
/// options. Where the options say it reads as the declaration beside it, it exports what that
/// declares.
///
/// # Errors
/// Returns protocol, input, or projection validation errors.
pub fn serve_precomputed_or(
    mut missing: impl FnMut(crate::Input<'_>, &mut StructuredDataWriter) -> Result<(), String>,
) -> Result<(), Box<dyn std::error::Error>> {
    // A store is read once per project options, when the first file is transformed; a host that
    // rewrites a store changes another option, which the checker folds into its cache key too.
    let mut projects: HashMap<String, Named> = HashMap::new();
    let transform = |input: crate::Input<'_>, output: &mut StructuredDataWriter| {
        // A project without options, such as one a plain `tsc` run opens, projects every file.
        let Some(raw) = input.options else {
            return missing(input, output);
        };
        if !projects.contains_key(raw) {
            projects.insert(raw.to_owned(), Named::read(raw)?);
        }
        let named = &projects[raw];
        let stored = (named.store.as_ref()).and_then(|store| store.files.get(input.file_name));
        let Some(projection) = stored else {
            if let Some(declaration) = named.declaration(input.file_name) {
                write_exports(&declaration, output);
                return Ok(());
            }
            let input = crate::Input {
                untyped: (named.store.as_ref())
                    .is_some_and(|store| store.untyped.contains(input.file_name)),
                header: &named.header,
                ..input
            };
            return missing(input, output);
        };
        if projection.source != input.content {
            return Err("projection source does not match the native input".into());
        }
        write_projection(projection, output);
        Ok(())
    };
    crate::serve_on(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        "rsvelte-projection",
        transform,
    )
}

fn write_projection(projection: &Projection, output: &mut StructuredDataWriter) {
    output
        .begin_object()
        .key("extension")
        .write_string(&projection.extension)
        .key("text")
        .write_string(&projection.text)
        .key("mappings")
        .begin_array();
    for mapping in &projection.mappings {
        output.begin_array();
        for value in mapping {
            output.write_number(*value);
        }
        output.end_array();
    }
    output.end_array().end_object();
}
