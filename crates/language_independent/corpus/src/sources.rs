//! Where the corpus keeps things: `corpus/<family>/<source>/` holds `inputs.pack`,
//! `expected/<task>/<variant>.pack` from the official tools and, when written,
//! `actual/<task>/<variant>.pack` from rsvelte. Shared files live in `corpus/_registry/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::pack::Pack;

/// The corpus in this repository.
pub(crate) const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../corpus");

/// One registered source of one family.
#[derive(Debug)]
pub struct Source {
    pub family: String,
    pub name: String,
    pub dir: PathBuf,
}

impl Source {
    /// # Errors
    ///
    /// The pack cannot be read.
    pub fn inputs(&self) -> Result<Pack, String> {
        Pack::read(&self.dir.join("inputs.pack"))
    }

    pub(crate) fn expected(&self, task: &str) -> Result<Pack, String> {
        Pack::read(&self.pack("expected", task))
    }

    /// `<dir>/<kind>/<task>/<variant>.pack`.
    #[must_use]
    pub(crate) fn pack(&self, kind: &str, task: &str) -> PathBuf {
        let (task, variant) = crate::task_files::location(task);
        self.dir
            .join(kind)
            .join(task)
            .join(format!("{variant}.pack"))
    }

    /// The key of the unit at `path` in the ledger and `units.toml`.
    pub(crate) fn key(&self, path: &str) -> String {
        format!("{}/{}/{path}", self.family, self.name)
    }
}

/// Every source below `root`: a corpus root, a family directory or a source directory, found by
/// its `inputs.pack`, in path order.
///
/// # Errors
///
/// `root` is not a directory, or not in a corpus.
///
/// # Panics
///
/// Never: a source directory is two levels below the corpus.
pub fn sources(root: &Path) -> Result<Vec<Source>, String> {
    let root = rsvelte_kernel::source::paths::canonicalize(root)
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let corpus = root
        .ancestors()
        .find(|a| a.join("_registry").is_dir())
        .ok_or_else(|| {
            format!(
                "{}: not in a corpus (no _registry/ above it)",
                root.display()
            )
        })?;
    let depth = root.components().count() - corpus.components().count();
    let source_dirs = match depth {
        0 => {
            let mut all = Vec::new();
            for family in subdirectories(&root)? {
                all.extend(subdirectories(&family)?);
            }
            all
        }
        1 => subdirectories(&root)?,
        _ => vec![
            root.ancestors()
                .nth(depth - 2)
                .expect("depth counted")
                .to_owned(),
        ],
    };
    Ok(source_dirs
        .into_iter()
        .filter(|d| d.join("inputs.pack").is_file())
        .map(|dir| {
            let name = |p: &Path| {
                p.file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned())
            };
            Source {
                family: name(dir.parent().expect("a source is in a family")),
                name: name(&dir),
                dir,
            }
        })
        .collect())
}

/// The directories in `dir`, in name order, without the `_`-prefixed ones (`_registry`).
fn subdirectories(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('_'))
        })
        .collect();
    found.sort_unstable();
    Ok(found)
}

/// What a unit's table in `units.toml` says.
#[derive(Deserialize, Default, Debug)]
pub(crate) struct UnitTable {
    /// `<task>` or `<task>/<variant>` to the reason it is not compared.
    #[serde(default)]
    skip: BTreeMap<String, String>,
}

impl UnitTable {
    pub(crate) fn skips(&self, task: &str) -> bool {
        let (name, _) = crate::task_files::location(task);
        self.skip.contains_key(task) || self.skip.contains_key(name)
    }
}

/// Adds the skips of `unparseable.txt`, which regen writes: `<unit
/// key>\t<task>/<variant>\t<reason>`.
fn add_unparseable(units: &mut BTreeMap<String, UnitTable>, text: &str) -> Result<(), String> {
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let mut fields = line.splitn(3, '\t');
        let (Some(key), Some(task), Some(reason)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("not <unit key>\\t<task>\\t<reason>: {line}"));
        };
        (units.entry(key.to_owned()).or_default().skip)
            .entry(task.to_owned())
            .or_insert_with(|| reason.to_owned());
    }
    Ok(())
}

/// A task that compares one file of another task's official output (`readers.toml`).
#[derive(Deserialize, Debug)]
pub(crate) struct Reader {
    /// The `<task>/<variant>` whose pack holds the file.
    pub(crate) pack: String,
    pub(crate) file: String,
}

/// A source's entry in `sources.json`, as far as the comparison reads it.
#[derive(Deserialize, Debug)]
struct SourceEntry {
    id: String,
    /// The only tasks that run on the source, when it was made for them.
    #[serde(default)]
    tasks: Option<Vec<String>>,
}

/// The shared files of the corpus.
pub(crate) struct Registry {
    pub(crate) dir: PathBuf,
    pub(crate) units: BTreeMap<String, UnitTable>,
    /// Each reader task by name.
    pub(crate) readers: BTreeMap<String, Reader>,
    /// The tasks of each source made for some tasks only, as `sources.json` names them.
    tasks: BTreeMap<String, Vec<String>>,
}

impl Registry {
    pub(crate) fn read(corpus: &Path) -> Result<Self, String> {
        let dir = corpus.join("_registry");
        let read = |name: &str| {
            let file = dir.join(name);
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))
        };
        let mut units =
            toml::from_str(&read("units.toml")?).map_err(|e| format!("units.toml: {e}"))?;
        add_unparseable(&mut units, &read("unparseable.txt")?)
            .map_err(|e| format!("unparseable.txt: {e}"))?;
        let readers =
            toml::from_str(&read("readers.toml")?).map_err(|e| format!("readers.toml: {e}"))?;
        let entries: Vec<SourceEntry> = serde_json::from_str(&read("sources.json")?)
            .map_err(|e| format!("sources.json: {e}"))?;
        let tasks = (entries.into_iter())
            .filter_map(|e| Some((e.id, e.tasks?)))
            .collect();
        Ok(Self {
            dir,
            units,
            readers,
            tasks,
        })
    }

    /// Whether `task`, as `<task>/<variant>`, runs on the units of the source named `source`.
    pub(crate) fn runs(&self, source: &str, task: &str) -> bool {
        let (name, _) = crate::task_files::location(task);
        self.tasks
            .get(source)
            .is_none_or(|tasks| tasks.iter().any(|t| t == name || t == task))
    }

    /// Whether `table` skips `pack`'s task and every task that reads one of its files.
    pub(crate) fn skips_every_reader(&self, table: &UnitTable, pack: &str) -> bool {
        table.skips(pack)
            && self
                .readers
                .iter()
                .filter(|(_, r)| r.pack == pack)
                .all(|(task, _)| table.skips(task))
    }
}

#[cfg(test)]
mod tests;
