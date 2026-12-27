//! The components that the `imports` of a `package.json` take from another package. TypeScript 7
//! loses there that a content mapper reads the file: it reports TS6263 and does not load it. It
//! loads the same file through `paths`, which it reads before `imports`.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;
use rsvelte_typescript_api::{DiagnosticKind, Layer, Project, Session};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::untyped::matched;
use crate::Import;
use crate::check::FileReader;

/// Writes compiler options over those of the tsconfig a config extends.
pub(super) type WriteOptions<'a> = &'a dyn Fn(&mut StructuredDataWriter);

/// How to read the files of a project and to write its config.
pub(super) struct Reading<'a> {
    /// The reader of a file that a content mapper reads.
    pub(super) reader: &'a dyn Fn(&Path) -> Option<FileReader>,
    /// The text of the project's config with these root files and options.
    pub(super) config: &'a dyn Fn(&[PathBuf], WriteOptions<'_>) -> String,
}

/// Opens `configs` again where the project of the first, in `opened`, imports components that
/// `imports` take from another package, with these in its `paths`. It also returns those
/// components.
///
/// # Errors
/// The checker fails.
pub(super) fn open(
    session: &mut Session,
    configs: &[&Path],
    layer: &mut Layer,
    mut opened: Vec<Project>,
    reading: &Reading<'_>,
) -> Result<(Vec<Project>, Vec<PathBuf>), String> {
    let Some(project) = opened.first() else {
        return Ok((opened, Vec::new()));
    };
    let (roots, own) = (project.root_files.clone(), project.paths.clone());
    let mut packages = Packages::default();
    let mut known = BTreeMap::new();
    let mut added = BTreeMap::new();
    // A component that loads may import another one so. A use stays known when `paths` makes its
    // file leave the program, so the rounds end.
    while let Some(project) = opened.first() {
        let files = session.source_file_names(project)?;
        let mut uses = packages.uses(&files, layer, reading);
        uses.retain(|new| !known.contains_key(new));
        if uses.is_empty() {
            break;
        }
        known.extend(components(session, configs[0], layer, reading, uses)?);
        let components = with_one_meaning(&known);
        if components == added {
            break;
        }
        let options = |output: &mut StructuredDataWriter| write_paths(output, &own, &components);
        let text = (reading.config)(&roots, &options);
        layer.files.insert(configs[0].to_owned(), text);
        let again = session.open(configs, layer)?;
        session.release(project.snapshot)?;
        opened = again;
        added = components;
    }
    Ok((opened, added.into_values().collect()))
}

/// A specifier, and the file that asks the checker about it as the files that import it do.
type Use = (String, PathBuf);

/// The component of another package that each of `uses` reaches, if any, as the checker says of
/// files that import only these.
fn components(
    session: &mut Session,
    config: &Path,
    layer: &mut Layer,
    reading: &Reading<'_>,
    uses: BTreeSet<Use>,
) -> Result<BTreeMap<Use, Option<PathBuf>>, String> {
    let mut probes: BTreeMap<PathBuf, String> = BTreeMap::new();
    for (specifier, probe) in &uses {
        let mut import = StructuredDataWriter::new(false);
        import.write_string(specifier);
        // TypeScript 7 panics on an import of a value from `x.ts` by such a specifier.
        let text = probes.entry(probe.clone()).or_default();
        text.extend(["export type * from ", &import.finish(), ";\n"]);
    }
    let files: Vec<PathBuf> = probes.keys().cloned().collect();
    let config = config.with_file_name(PROBE_CONFIG);
    let text = (reading.config)(&files, &|output| {
        output.key("allowArbitraryExtensions").write_boolean(false);
    });
    layer.files.extend(probes);
    layer.files.insert(config.clone(), text);
    let opened = session.open(&[&config], layer)?;
    for file in files.iter().chain([&config]) {
        layer.files.remove(file);
    }
    let project = opened.first().ok_or("the checker opened no probe")?;
    let asked: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let found = session.diagnostics(project, DiagnosticKind::Semantic, Some(&asked))?;
    session.release(project.snapshot)?;
    let mut components: BTreeMap<Use, Option<PathBuf>> =
        uses.into_iter().map(|asked| (asked, None)).collect();
    for found in found.into_iter().filter(|found| found.code == NEEDS_OPTION) {
        if let Some((specifier, path)) = resolution(&found.text)
            && let Some(probe) = found.file_name
            && (reading.reader)(path).is_some()
        {
            components.insert((specifier.to_owned(), probe), Some(path.to_owned()));
        }
    }
    Ok(components)
}

/// The start of a [`Use`]'s file name, in the directory of the package that imports.
const PROBE: &str = ".rsvelte.imports.";
const PROBE_CONFIG: &str = ".rsvelte.imports.json";

/// The component of each specifier of `known` that reaches the same one in all its uses: `paths`
/// holds for the whole project.
fn with_one_meaning(known: &BTreeMap<Use, Option<PathBuf>>) -> BTreeMap<String, PathBuf> {
    let mut meanings: BTreeMap<&str, Option<&PathBuf>> = BTreeMap::new();
    for ((specifier, _), component) in known {
        meanings
            .entry(specifier)
            .and_modify(|first| *first = first.filter(|first| Some(*first) == component.as_ref()))
            .or_insert(component.as_ref());
    }
    (meanings.into_iter())
        .filter_map(|(specifier, component)| Some((specifier.to_owned(), component?.clone())))
        .collect()
}

/// Writes the `paths` option: the project's `own`, with `components` by specifier.
fn write_paths(
    output: &mut StructuredDataWriter,
    own: &[(String, Vec<PathBuf>)],
    components: &BTreeMap<String, PathBuf>,
) {
    output.key("paths").begin_object();
    for (pattern, targets) in own.iter().filter(|(own, _)| !components.contains_key(own)) {
        output.key(pattern).begin_array();
        for target in targets {
            output.write_string(&paths::typescript(target));
        }
        output.end_array();
    }
    for (specifier, path) in components {
        output
            .key(specifier)
            .begin_array()
            .write_string(&paths::typescript(path))
            .end_array();
    }
    output.end_object();
}

/// "Module '{0}' was resolved to '{1}', but '--allowArbitraryExtensions' is not set."
const NEEDS_OPTION: u32 = 6263;

/// The specifier and the file of a [`NEEDS_OPTION`] message.
fn resolution(message: &str) -> Option<(&str, &Path)> {
    let (specifier, rest) =
        (message.strip_prefix("Module '")?).split_once("' was resolved to '")?;
    let (path, _) = rest.rsplit_once("', but '")?;
    Some((specifier, Path::new(path)))
}

/// The package that holds each directory, where it has `imports`.
#[derive(Default)]
struct Packages(HashMap<PathBuf, Option<Rc<Package>>>);

impl Packages {
    /// The imports of `files` that go by the `imports` of their package; none where no package
    /// takes one of them from another package.
    fn uses(&mut self, files: &[PathBuf], layer: &Layer, reading: &Reading<'_>) -> BTreeSet<Use> {
        let mut in_package = |file: &PathBuf| Some((file.clone(), self.of(file.parent()?)?));
        let files: Vec<(PathBuf, Rc<Package>)> = files.iter().filter_map(&mut in_package).collect();
        if !(files.iter()).any(|(_, package)| package.imports.values().any(Target::is_a_package)) {
            return BTreeSet::new();
        }
        let mut uses = BTreeSet::new();
        let mut crosses = false;
        for (file, package) in &files {
            // `.mts` and `.cts` read their own conditions of `imports`.
            let extension = (file.extension().and_then(OsStr::to_str))
                .filter(|extension| ["mts", "cts"].contains(extension))
                .unwrap_or("ts");
            let probe = package.directory.join(format!("{PROBE}{extension}"));
            for import in imports_of(file, layer, reading) {
                if import.specifier.starts_with('#') {
                    crosses |= package.takes_from_another(&import.specifier);
                    uses.insert((import.specifier, probe.clone()));
                }
            }
        }
        if crosses { uses } else { BTreeSet::new() }
    }

    fn of(&mut self, directory: &Path) -> Option<Rc<Package>> {
        if let Some(known) = self.0.get(directory) {
            return known.clone();
        }
        let package = std::fs::read_to_string(directory.join("package.json")).map_or_else(
            |_| self.of(directory.parent()?),
            |text| Package::read(directory, &text).map(Rc::new),
        );
        self.0.insert(directory.to_owned(), package.clone());
        package
    }
}

/// The modules `file` names, as `layer` holds it or else the disk.
fn imports_of(file: &Path, layer: &Layer, reading: &Reading<'_>) -> Vec<Import> {
    let text = (layer.files.get(file)).map_or_else(
        || Cow::Owned(std::fs::read_to_string(file).unwrap_or_default()),
        |text| Cow::Borrowed(text.as_str()),
    );
    // Most files import nothing so, and need no parse.
    if !text.contains("'#") && !text.contains("\"#") {
        return Vec::new();
    }
    super::imports_in(file, &text, (reading.reader)(file))
}

struct Package {
    directory: PathBuf,
    imports: HashMap<String, Target>,
}

impl Package {
    fn read(directory: &Path, text: &str) -> Option<Self> {
        #[derive(Deserialize)]
        struct Manifest {
            imports: HashMap<String, Target>,
        }
        let manifest: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        Some(Self {
            directory: directory.into(),
            imports: manifest.imports,
        })
    }

    fn takes_from_another(&self, specifier: &str) -> bool {
        (self.imports.iter())
            .any(|(pattern, target)| matched(pattern, specifier).is_some() && target.is_a_package())
    }
}

/// What an entry of `imports` gives.
#[derive(Deserialize)]
#[serde(untagged)]
enum Target {
    Path(String),
    Alternatives(Vec<Self>),
    Conditions(HashMap<String, Self>),
    Other(IgnoredAny),
}

impl Target {
    fn is_a_package(&self) -> bool {
        match self {
            Self::Path(path) => !path.starts_with(['.', '/']),
            Self::Alternatives(targets) => targets.iter().any(Self::is_a_package),
            Self::Conditions(targets) => targets.values().any(Self::is_a_package),
            Self::Other(_) => false,
        }
    }
}

#[cfg(test)]
mod tests;
