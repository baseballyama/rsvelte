use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

use rsvelte_kernel::output::emitter::{Atom, Mapping};
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;

use super::untyped::Texts;
use super::{CheckRequest, declared};
use crate::check::StandIn;

#[derive(Debug)]
pub(crate) struct ContentMappedInput {
    pub source: String,
    /// The extension the checker reads the projection as.
    pub generated_extension: &'static str,
    pub mappings: Vec<Mapping>,
    pub atoms: Vec<Atom>,
}

/// Extensions the checker reads as JavaScript or TypeScript without a content mapper.
const SCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

impl CheckRequest<'_> {
    /// The absolute path the checker reads document `index` at: its own path for a script or a
    /// content-mapped document, and `<path>.ts` for generated TypeScript, which an import of the
    /// document reaches as TypeScript resolves `./App.vue` to `./App.vue.ts`. A document whose
    /// imports read the declaration beside it has a path that no import names, since the mapper
    /// serves the declaration at its own.
    pub(super) fn checked_path(&self, root: &Path, index: usize) -> PathBuf {
        let path = normalized(&root.join(&self.documents[index]));
        if self.mapped(index).is_some() && self.env.reads_declaration(&path) {
            declared::source_path(&path)
        } else if self.checked_at_own_path(&path, index) {
            path
        } else {
            let mut name = path.into_os_string();
            name.push(".ts");
            name.into()
        }
    }

    fn checked_at_own_path(&self, path: &Path, index: usize) -> bool {
        let script = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SCRIPT_EXTENSIONS.contains(&e));
        self.mapped(index).is_some() || script
    }

    /// Whether the checker reads document `index` at its own path with the text the disk holds
    /// there, which the host read from it.
    pub(super) fn checked_as_on_disk(&self, root: &Path, index: usize) -> bool {
        let path = normalized(&root.join(&self.documents[index]));
        self.on_disk[index] && self.checked_path(root, index) == path
    }

    /// Document `index`'s content-mapped input, if it has one.
    pub(super) fn mapped(&self, index: usize) -> Option<&ContentMappedInput> {
        self.mapped_files.get(index).and_then(Option::as_ref)
    }

    /// The text the checker reads for document `index`: its source when content-mapped, else its
    /// projection.
    pub(super) fn text(&self, index: usize) -> &str {
        self.mapped(index)
            .map_or(self.files[index], |mapped| &mapped.source)
    }

    /// Where the checker reads each stand-in, and the stand-in, but for a document whose imports
    /// read the declaration beside it.
    pub(super) fn stand_ins<'a>(
        &'a self,
        root: &'a Path,
    ) -> impl Iterator<Item = (PathBuf, &'a StandIn)> + 'a {
        self.stand_ins
            .iter()
            .map(move |(path, stand_in)| (normalized(&root.join(path)), stand_in))
            .filter(|(path, _)| !self.env.reads_declaration(path))
    }

    /// The mapper of `package` for the extensions of the languages, in place of those the tsconfig
    /// names.
    pub(super) fn write_mapper_config(
        &self,
        output: &mut StructuredDataWriter,
        package: &str,
        store: &Path,
    ) {
        if self.env.content_mapper.is_none() || self.mapped_extensions.is_empty() {
            write_no_mappers(output);
            return;
        }
        output
            .key("contentMappers")
            .begin_array()
            .begin_object()
            .key("package")
            .write_string(package)
            .key("extensions")
            .begin_array();
        for extension in &self.mapped_extensions {
            output.write_string(extension);
        }
        output
            .end_array()
            .key("options")
            .begin_object()
            .key("projections")
            .write_string(&store.to_string_lossy());
        write_declared(output, &self.env.declared);
        output.end_object().end_object().end_array();
    }
}

/// Limits a tsconfig to the root files `files`, in place of those it inherits.
pub(super) fn write_files(output: &mut StructuredDataWriter, files: &[PathBuf]) {
    output.key("include").begin_array().end_array();
    output.key("files").begin_array();
    for file in files {
        output.write_string(&paths::typescript(file));
    }
    output.end_array();
}

/// Tells the mapper the extensions whose files an import reads by the declaration beside them.
pub(super) fn write_declared(output: &mut StructuredDataWriter, extensions: &[&str]) {
    output.key("declared").begin_array();
    for extension in extensions {
        output.write_string(extension);
    }
    output.end_array();
}

/// Turns off the content mappers of the tsconfig that a tsconfig rsvelte adds extends, such as
/// svelte-check's `@sveltejs/ts-content-mapper`: `extends` passes them on, and the checker would
/// run them on every component beside rsvelte's.
pub(super) fn write_no_mappers(output: &mut StructuredDataWriter) {
    output.key("contentMappers").begin_array().end_array();
}

/// The projection of an untyped JavaScript document: an `any` export and no import, as
/// TypeScript reads a JavaScript file it does not load, so nothing only the document imports is
/// loaded either.
const UNTYPED: &str = "export const untyped = /** @type {any} */ (0);\n\
    /** @typedef {any} untyped */\nexport default untyped;\n";

/// The precomputed mapper's store: each content-mapped document's projection by checked path,
/// with those in `texts` in place of their own, by document, and those at the paths of `untyped`
/// read as untyped JavaScript, and the sorted `packaged`
/// components, which are no documents, that the mapper projects with an `any` default export.
fn store_json(
    req: &CheckRequest<'_>,
    root: &Path,
    paths: &[PathBuf],
    (untyped, packaged): (&HashSet<PathBuf>, &[&Path]),
    texts: &BTreeMap<usize, Texts>,
) -> String {
    let mut output = StructuredDataWriter::new(false);
    output.begin_object().key("files").begin_object();
    let mut entry = |path: &Path, [source, text, extension]: [&str; 3], mappings, atoms| {
        output
            .key(&paths::typescript(path))
            .begin_object()
            .key("source")
            .write_string(source)
            .key("text")
            .write_string(text)
            .key("extension")
            .write_string(extension);
        rsvelte_typescript_content_mapper::write_mappings(mappings, atoms, &mut output);
        output.end_object();
    };
    for (index, path) in paths.iter().enumerate() {
        let Some(file) = req.mapped(index) else {
            continue;
        };
        let own = (file.source.as_str(), req.files[index]);
        let (source, text) = texts.get(&index).map_or(own, |texts| {
            let source = texts.source.as_deref().unwrap_or(own.0);
            (source, texts.projection.as_str())
        });
        if untyped.contains(path) {
            entry(path, [source, UNTYPED, ".js"], &[], &[]);
            continue;
        }
        let strings = [source, text, file.generated_extension];
        entry(path, strings, &file.mappings, &file.atoms);
    }
    // A stand-in reads as the script it is.
    for (path, StandIn { text, .. }) in req.stand_ins(root) {
        if packaged.binary_search(&path.as_path()).is_err() {
            entry(&path, [text, text, ".ts"], &[], &[]);
        }
    }
    output.end_object().key("untyped").begin_array();
    for path in packaged {
        output.write_string(&paths::typescript(path));
    }
    output.end_array().end_object();
    output.finish()
}

/// The store to read where the components at the paths of `untyped` read as untyped JavaScript:
/// `store` where it already says so, else one beside it whose projections of the documents among
/// them are [`UNTYPED`] and which reads `texts` in place of the projections of their documents.
/// Where `all` JavaScript is untyped, the run declares it to the projections of the components that
/// are no documents. The mapper reads a store once per options, so this one has a name of its own.
pub(super) fn untyped_store(
    req: &CheckRequest<'_>,
    root: &Path,
    paths: &[PathBuf],
    (untyped, all): (&HashSet<PathBuf>, bool),
    texts: &BTreeMap<usize, Texts>,
    store: PathBuf,
) -> Result<PathBuf, String> {
    let mut packaged: Vec<&Path> = Vec::new();
    if !all && !untyped.is_empty() {
        let documents: HashSet<&PathBuf> = paths.iter().collect();
        packaged.extend(
            (untyped.iter())
                .filter(|path| !documents.contains(path))
                .map(PathBuf::as_path),
        );
        packaged.sort_unstable();
    }
    if packaged.is_empty()
        && !paths.iter().any(|path| untyped.contains(path))
        && !texts.keys().any(|&file| req.mapped(file).is_some())
    {
        return Ok(store);
    }
    let path = store.with_file_name("projections-untyped.json");
    std::fs::write(
        &path,
        store_json(req, root, paths, (untyped, &packaged), texts),
    )
    .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Writes the store of `req`'s projections and the mapper's package in `support`, and returns
/// the package's directory.
pub(super) fn write_mapper(
    req: &CheckRequest<'_>,
    binary: &Path,
    support: &Path,
    store: &Path,
    root: &Path,
    paths: &[PathBuf],
) -> Result<PathBuf, String> {
    std::fs::write(
        store,
        store_json(req, root, paths, (&HashSet::new(), &[]), &BTreeMap::new()),
    )
    .map_err(|e| format!("{}: {e}", store.display()))?;
    let package = support.join(super::MAPPER_PACKAGE);
    std::fs::create_dir_all(&package).map_err(|e| e.to_string())?;
    std::fs::write(
        package.join("package.json"),
        package_json(super::MAPPER_PACKAGE, binary),
    )
    .map_err(|e| e.to_string())?;
    Ok(package)
}

pub(super) fn package_json(name: &str, binary: &Path) -> String {
    let mut output = StructuredDataWriter::new(false);
    output
        .begin_object()
        .key("name")
        .write_string(name)
        .key("version")
        .write_string(env!("CARGO_PKG_VERSION"))
        .key("typescript")
        .begin_object()
        .key("contentMapper")
        .begin_object()
        .key("exec")
        .begin_array()
        .write_string(&binary.to_string_lossy())
        .end_array()
        .end_object()
        .end_object()
        .end_object();
    output.finish()
}

/// `path` without `.` and with each `..` taken back, as the checker spells file names.
pub(super) fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}
