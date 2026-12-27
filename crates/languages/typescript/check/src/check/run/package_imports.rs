//! The components that the `imports` of a `package.json` take from another package. TypeScript 7
//! loses there that a content mapper reads the file: it reports TS6263 and does not load it. It
//! loads the same file through `paths`, which it reads before `imports`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;
use rsvelte_typescript_api::{DiagnosticKind, Layer, Project, Session};
use serde::Deserialize;
use serde::de::IgnoredAny;

/// `compilerOptions.paths`: each pattern and its targets.
pub(super) type Paths = Vec<(String, Vec<PathBuf>)>;

/// What tells the components apart in a project's files.
pub(super) struct Files<'a> {
    /// Whether a file may import a specifier that starts with `#`.
    pub(super) import: &'a dyn Fn(&Path) -> bool,
    /// Whether a content mapper reads a file.
    pub(super) mapped: &'a dyn Fn(&Path) -> bool,
}

/// Opens `configs` again where the project of the first, in `opened`, imports components that
/// `imports` take from another package, with these in its `paths`; `text` gives the first config
/// with these root files and `paths`. It also returns those components.
///
/// # Errors
/// The checker fails.
pub(super) fn open(
    session: &mut Session,
    configs: &[&Path],
    layer: &mut Layer,
    opened: Vec<Project>,
    files: &Files<'_>,
    text: &dyn Fn(&[PathBuf], &Paths) -> String,
) -> Result<(Vec<Project>, Vec<PathBuf>), String> {
    let Some(project) = opened.first() else {
        return Ok((opened, Vec::new()));
    };
    let components = components(session, project, files)?;
    if components.is_empty() {
        return Ok((opened, Vec::new()));
    }
    let mut paths = project.paths.clone();
    paths.retain(|(pattern, _)| !components.contains_key(pattern));
    paths.extend(
        (components.iter()).map(|(specifier, path)| (specifier.clone(), vec![path.clone()])),
    );
    let text = text(&project.root_files, &paths);
    layer.files.insert(configs[0].to_owned(), text);
    let again = session.open(configs, layer)?;
    session.release(project.snapshot)?;
    Ok((again, components.into_values().collect()))
}

/// By specifier, the components of other packages that the files of `project` import by `imports`.
fn components(
    session: &mut Session,
    project: &Project,
    files: &Files<'_>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut packages = Packages::default();
    // The program's files are asked for only where the project's own packages need them.
    if !(project.root_files.iter()).any(|file| packages.name_another(file)) {
        return Ok(BTreeMap::new());
    }
    let program = session.source_file_names(project)?;
    let importers: Vec<&Path> = (program.iter().map(PathBuf::as_path))
        .filter(|file| packages.name_another(file) && (files.import)(file))
        .collect();
    if importers.is_empty() {
        return Ok(BTreeMap::new());
    }
    let found = session.diagnostics(project, DiagnosticKind::Semantic, Some(&importers))?;
    Ok((found.iter())
        .filter_map(|found| resolution(found.code, &found.text))
        .filter(|(specifier, path)| specifier.starts_with('#') && (files.mapped)(path))
        .map(|(specifier, path)| (specifier.to_owned(), path.to_owned()))
        .collect())
}

/// Writes `paths` in the `compilerOptions` of a tsconfig.
pub(super) fn write_paths(output: &mut StructuredDataWriter, paths: &Paths) {
    output.key("paths").begin_object();
    for (pattern, targets) in paths {
        output.key(pattern).begin_array();
        for target in targets {
            output.write_string(&paths::typescript(target));
        }
        output.end_array();
    }
    output.end_object();
}

/// The parts of the messages that name a specifier and the file it reaches without loading it:
/// TS6263, and TS7016 where the project allows every extension.
const UNLOADED: [(u32, [&str; 3]); 2] = [
    (6263, ["Module '", "' was resolved to '", "', but '"]),
    (
        7016,
        [
            "Could not find a declaration file for module '",
            "'. '",
            "' implicitly has an 'any' type",
        ],
    ),
];

/// The specifier and the file of an [`UNLOADED`] message.
fn resolution(code: u32, message: &str) -> Option<(&str, &Path)> {
    let (_, [start, middle, end]) = UNLOADED.iter().find(|(known, _)| *known == code)?;
    let (specifier, rest) = message.strip_prefix(start)?.split_once(middle)?;
    let (path, _) = rest.rsplit_once(end)?;
    Some((specifier, Path::new(path)))
}

/// Whether the `imports` of the package of each directory's files name another package.
#[derive(Default)]
struct Packages(HashMap<PathBuf, bool>);

impl Packages {
    fn name_another(&mut self, file: &Path) -> bool {
        (file.parent()).is_some_and(|directory| self.of(directory))
    }

    fn of(&mut self, directory: &Path) -> bool {
        if let Some(&known) = self.0.get(directory) {
            return known;
        }
        let names = std::fs::read_to_string(directory.join("package.json")).map_or_else(
            |_| directory.parent().is_some_and(|above| self.of(above)),
            |text| {
                serde_json::from_str::<Package>(text.trim_start_matches('\u{feff}'))
                    .is_ok_and(|package| package.imports.values().any(Target::is_a_package))
            },
        );
        self.0.insert(directory.to_owned(), names);
        names
    }
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    imports: HashMap<String, Target>,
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
