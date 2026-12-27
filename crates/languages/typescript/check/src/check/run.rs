//! One run of the type checker over a batch of projections: the file layer, the overlay
//! tsconfig and the mapper's store go in, findings located in each document come out.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use base::{BaseProject, base_project};
use overlay::{overlay_roots, tsconfig_json};
use rsvelte_kernel::performance::measurement;
use rsvelte_kernel::source::paths;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_typescript_api::{Layer, Position, Project, Session};
use shares::{Checked, Helpers, Idle, Modules, check_shares};
use untyped::{UntypedDocuments, UntypedImport, UntypedJavaScript, ambient};

use super::{StandIn, Tsc, TypeScriptEnv};
use crate::type_checker::{CONTRACT, TypeChecker};

#[derive(Debug)]
pub(crate) struct CheckRequest<'a> {
    /// Each document's path as the user knows it; a relative one is beside the tsconfig.
    pub documents: Vec<String>,
    /// Generated TypeScript, one per document.
    pub files: Vec<&'a str>,
    pub mapped_files: Vec<Option<ContentMappedInput>>,
    /// The extensions of the languages the checker reads through the content mapper, with or
    /// without a document of theirs.
    pub mapped_extensions: BTreeSet<&'static str>,
    /// What the documents' languages add to the project.
    pub env: &'a TypeScriptEnv,
    /// Documents the run does not check, by path, with what an import of each one reads.
    pub stand_ins: Vec<(String, StandIn)>,
    /// Each document's imports.
    pub imports: Vec<Vec<CheckedImport>>,
    /// Whether the text the checker reads of each document is what the disk holds in its file.
    pub on_disk: Vec<bool>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TypeScriptDiagnostic {
    /// Index into [`CheckRequest::files`].
    pub file: usize,
    pub code: u32,
    /// The message chain, one line per link, indented two spaces per level (as svelte-check and
    /// `ts.flattenDiagnosticMessageText(…, "\n")` render it).
    pub message: String,
    /// Byte range in the input: original for content-mapped files, generated otherwise. `None`
    /// in code a content mapper synthesized, which no source range explains.
    pub span: Option<Span>,
    /// Where a finding in code a content mapper synthesized starts in the text it generated.
    pub synthesized: Option<Position>,
    /// A syntax error, which TypeScript reports before the other findings of a file.
    pub syntactic: bool,
}

/// A run's findings, and the directory of its project.
#[derive(Debug)]
pub(crate) struct Report {
    pub diagnostics: Vec<TypeScriptDiagnostic>,
    /// Whether TypeScript loads no document of this index, so svelte-check does not report it.
    pub unloaded: Vec<bool>,
    /// The tsconfig's directory, or the current one: a real path.
    pub root: PathBuf,
}

static RUN: AtomicU32 = AtomicU32::new(0);

/// The directory beside each project root that holds the files rsvelte adds, such as the
/// declarations. It exists only in the checker's file layer.
const OVERLAY: &str = ".rsvelte";
/// The tsconfig the checker checks, which extends the project's. It and every other tsconfig
/// rsvelte adds sit beside the project's, since TypeScript reads `${configDir}` and the default
/// `rootDir` as the directory of the tsconfig it opens.
const OVERLAY_CONFIG: &str = ".rsvelte.tsconfig.json";
const MAPPER_PACKAGE: &str = "rsvelte-content-mapper";

impl Tsc {
    /// # Errors
    ///
    /// A message if the projections cannot be written, the checker cannot run, or it reports a
    /// diagnostic outside every document.
    pub(crate) fn check(&self, req: &CheckRequest<'_>) -> Result<Report, String> {
        if req.env.content_mapper.is_none() && req.mapped_files.iter().any(Option::is_some) {
            return Err("content-mapped inputs require a mapper executable".into());
        }
        // Only what the mapper process reads is on the disk: its package and the projections.
        in_temporary_directory("rsvelte-tsc", |dir| self.check_with(dir, req))
    }

    /// The tsconfig, and where a document with a relative path is: beside the tsconfig, else in
    /// the current directory, as the command line resolves it. The checker names files by their
    /// real path, such as `/private/var` for `/var`, so both are real paths.
    fn root(&self) -> Result<(Option<PathBuf>, PathBuf), String> {
        let real = |p: &Path| paths::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()));
        match &self.tsconfig {
            Some(config) => {
                let config = real(config)?;
                let root = config.parent().map(Path::to_owned);
                Ok((Some(config), root.ok_or("a tsconfig has a directory")?))
            }
            None => Ok((
                None,
                real(&std::env::current_dir().map_err(|e| e.to_string())?)?,
            )),
        }
    }

    fn check_with(&self, support: &Path, req: &CheckRequest<'_>) -> Result<Report, String> {
        let (base, root) = self.root()?;
        let paths: Vec<PathBuf> = (0..req.files.len())
            .map(|i| req.checked_path(&root, i))
            .collect();
        let overlay = root.join(OVERLAY);
        let (mut layer, store, declarations) = layer(req, support, &root, &overlay, &paths)?;
        let failed = |e: String| format!("{e}; rsvelte needs {CONTRACT}");
        let _p = measurement::phase("ts.tsc");
        let javascript = untyped::javascript_documents(req, &root, &paths);
        let (mut session, left, mut own) = self
            .own_project(
                req,
                (base.as_deref(), &root),
                (&overlay, &store),
                (&javascript, &paths),
                &mut layer,
            )
            .map_err(failed)?;
        let all_untyped = own.untyped == UntypedJavaScript::All;
        let (roots, adds_roots) = overlay_roots(
            req,
            (&root, &paths),
            &mut own,
            declarations,
            (&overlay, &mut layer),
        );
        let mut external = std::mem::take(&mut own.selected.external);
        let documents = (root.as_path(), paths.as_slice(), own.untyped);
        // Where the selection resolved the imports, the components a search of `node_modules`
        // finds read as untyped in the one check.
        let resolved = own.modules.take();
        let untyped_projections = match &resolved {
            Some(modules) => untyped_store(req, documents, modules, &mut external, &store)?,
            None => None,
        };
        let store = untyped_projections.clone().unwrap_or(store);
        let config = root.join(OVERLAY_CONFIG);
        layer.files.insert(
            config.clone(),
            tsconfig_json(base.as_deref(), req, &own, &roots, Some(&store)),
        );
        let mut files: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        // Where an import of JavaScript may be untyped, the checker resolves each import.
        let resolve = resolved.is_none() && (all_untyped || !external.is_empty());
        let resolve = resolve.then_some((req, paths.as_slice(), &javascript));
        // Where the overlay adds no root, no `paths` and no option, and the layer only what the
        // disk holds, the check's project is the one the listing opened.
        let opened = if untyped_projections.is_some() {
            Some(open_loaded(&mut session, &config, &layer, &mut files).map_err(failed)?)
        } else {
            (left.check.zip(left.open)).filter(|_| {
                !adds_roots
                    && req.env.paths.is_empty()
                    && !own.script_modules
                    && resolve.is_none()
                    && as_on_disk(req, (&root, &paths), &layer, &config)
            })
        };
        let helpers = self.helpers(paths.len(), &root, left.open);
        let shares = (config.as_path(), opened);
        let (mut checked, idle) =
            check_shares(&mut session, helpers, shares, &layer, &files, resolve).map_err(failed)?;
        let again = match resolved {
            Some(modules) => {
                checked.modules = modules;
                None
            }
            None => untyped_store(req, documents, &checked.modules, &mut external, &store)?,
        };
        if let Some(untyped_store) = again {
            // The components a search of `node_modules` finds read as untyped JavaScript, which
            // the projections say, so the files are checked again with them, by as many
            // processes as checked them before.
            let text = tsconfig_json(base.as_deref(), req, &own, &roots, Some(&untyped_store));
            let again = (config.as_path(), text, &mut layer, &mut files);
            let first = (checked, idle);
            checked = (self.check_again(&mut session, again, first, &root)).map_err(failed)?;
        }
        let untyped_documents = UntypedDocuments {
            all: all_untyped,
            javascript,
            external,
        };
        let mut untyped = untyped::imports(req, &checked.modules, &untyped_documents);
        let config = |roots: &[PathBuf]| tsconfig_json(base.as_deref(), req, &own, roots, None);
        let probed = (roots.as_slice(), &req.mapped_extensions);
        ambient::drop_matched(
            &mut session,
            &mut layer,
            &overlay,
            probed,
            &config,
            &mut untyped,
        )
        .map_err(failed)?;
        // The session ends when it drops, which frees the snapshot with the process.
        let unloaded = unloaded(&paths, &files, &untyped_documents, &own.selected.reached);
        let diagnostics = self.findings(
            req,
            checked,
            &path_index(&paths),
            &unloaded,
            (&untyped, own.reports_untyped),
        )?;
        Ok(Report {
            diagnostics,
            unloaded,
            root,
        })
    }

    /// What a second check of `files` finds with the tsconfig `text` at `config`, by as many
    /// processes as made the first check, with that check's modules; `files` keeps those its
    /// program loads.
    fn check_again(
        &self,
        session: &mut Session,
        (config, text, layer, files): (&Path, String, &mut Layer, &mut Vec<&Path>),
        (first, idle): (Checked, Vec<Idle>),
        root: &Path,
    ) -> Result<Checked, String> {
        layer.files.insert(config.to_owned(), text);
        let opened = open_loaded(session, config, layer, files)?;
        let helpers = Helpers {
            most: idle.len() + 1,
            at_once: true,
            idle,
            ..self.helpers(files.len(), root, None)
        };
        let (checked, _) =
            check_shares(session, helpers, (config, Some(opened)), layer, files, None)?;
        Ok(Checked {
            modules: first.modules,
            ..checked
        })
    }

    /// The checker's session, with what listing the project's files left of it, and the
    /// project's own root files, as its tsconfig `base` selects them, components included, which
    /// the overlay keeps.
    fn own_project(
        &self,
        req: &CheckRequest<'_>,
        (base, root): (Option<&Path>, &Path),
        overlay: (&Path, &Path),
        (javascript, paths): (&HashSet<PathBuf>, &[PathBuf]),
        layer: &mut Layer,
    ) -> Result<(Session, Left, BaseProject), String> {
        let listed = (self.listed.lock())
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let Some(listed) = listed else {
            let mut session = self.checker.session(root)?;
            let own = base_project(&mut session, base, req, overlay, javascript, paths, layer)?;
            return Ok((session, Left::default(), own));
        };
        let Listed {
            mut session,
            open,
            base: known,
            check,
        } = listed;
        // Where no document is mapped, the listing's project is the tsconfig's own.
        let unmapped = req.mapped_files.iter().all(Option::is_none) && req.stand_ins.is_empty();
        let open = Some(open);
        if let Some(own) = known.filter(|_| unmapped && base.is_some()) {
            return Ok((session, Left { open, check }, own));
        }
        // `base_project` opens its projects in a snapshot of their own.
        if let Some(check) = check {
            session.release(check.snapshot)?;
        }
        let own = base_project(&mut session, base, req, overlay, javascript, paths, layer)?;
        Ok((session, Left { open, check: None }, own))
    }

    /// The errors of `checked`, at the lines of the documents `index` names, with what
    /// TypeScript says of each `untyped` import where TS7016 is `reported`, but none in a document
    /// TypeScript does not load.
    fn findings(
        &self,
        req: &CheckRequest<'_>,
        checked: Checked,
        index: &HashMap<&Path, usize>,
        unloaded: &[bool],
        (untyped, reported): (&[UntypedImport<'_>], bool),
    ) -> Result<Vec<TypeScriptDiagnostic>, String> {
        let [program, syntactic, semantic] = checked.found;
        let lines: Vec<LineIndex> = (0..req.files.len())
            .map(|i| LineIndex::with_breaks(req.text(i), LineBreaks::Ecmascript))
            .collect();
        program
            .into_iter()
            .map(|d| (false, d))
            .chain(syntactic.into_iter().map(|d| (true, d)))
            .chain(semantic.into_iter().map(|d| (false, d)))
            // The command line reports errors only; svelte-check's errors are the oracle. A root
            // TypeScript does not find is a warning of the tsconfig in svelte-check, which checks
            // the rest.
            .filter(|(_, d)| d.is_error() && !(d.file_name.is_none() && d.code == FILE_NOT_FOUND))
            .map(|(syntactic, d)| {
                located(&d, index, &lines, syntactic).ok_or_else(|| unlocated(&self.checker, &d))
            })
            .filter(|found| {
                !found.as_ref().is_ok_and(|found| {
                    unloaded[found.file] || untyped::hides(found, (untyped, reported), req)
                })
            })
            .map(|found| {
                found.map(|found| TypeScriptDiagnostic {
                    message: declared::own_paths(found.message),
                    ..found
                })
            })
            .chain(
                untyped
                    .iter()
                    .filter(|import| !unloaded[import.file] && !import.silenced(req))
                    .filter_map(|import| import.finding(reported).map(Ok)),
            )
            .collect()
    }

    /// How many checker processes may share `files` documents: as many as asked, else one per
    /// `FILES_PER_PROCESS`, at most `MOST_PROCESSES` and the CPUs.
    fn processes(&self, files: usize) -> usize {
        let chosen = self.processes.map_or_else(
            || {
                let cpus = std::thread::available_parallelism().map_or(1, usize::from);
                files
                    .div_ceil(FILES_PER_PROCESS)
                    .min(MOST_PROCESSES)
                    .min(cpus)
            },
            usize::from,
        );
        chosen.clamp(1, files.max(1))
    }

    /// The checker processes that may join the session in checking `files` documents. They open
    /// the project at once when asked for by number, or when the project took longer than
    /// `AT_ONCE` to open in `listed`; otherwise only once the check's cost is known.
    fn helpers(&self, files: usize, root: &Path, listed: Option<Duration>) -> Helpers {
        Helpers {
            checker: self.checker.clone(),
            root: root.to_owned(),
            most: self.processes(files),
            at_once: self.processes.is_some() || listed.is_some_and(|open| open > AT_ONCE),
            idle: Vec::new(),
        }
    }
}

/// What listing the project's files left for the check: how long it took to open the project,
/// and the project the check checks where it adds nothing to it.
#[derive(Default)]
struct Left {
    open: Option<Duration>,
    check: Option<Project>,
}

/// Whether the checker reads every file of `layer` but `config` as the disk holds it, as it reads
/// a file the layer does not hold. Only the files that are not documents the host read from the
/// disk are read again.
fn as_on_disk(
    req: &CheckRequest<'_>,
    (root, paths): (&Path, &[PathBuf]),
    layer: &Layer,
    config: &Path,
) -> bool {
    let read: HashSet<&Path> = (0..paths.len())
        .filter(|&i| req.checked_as_on_disk(root, i))
        .map(|i| paths[i].as_path())
        .collect();
    let files: Vec<_> = (layer.files.iter())
        .filter(|(path, _)| *path != config && !read.contains(path.as_path()))
        .collect();
    let same = rsvelte_kernel::performance::parallel::map(&files, |(path, text)| {
        std::fs::read(path).is_ok_and(|disk| disk == text.as_bytes())
    });
    same.into_iter().all(|same| same)
}

/// How long opening a project may take before its helpers open it before the check's cost is
/// known: waiting to measure the cost delays them by about as long.
const AT_ONCE: Duration = Duration::from_millis(500);

/// Runs `work` in a new temporary directory, given by its real path, as the checker names files,
/// and removes the directory after.
fn in_temporary_directory<T>(
    prefix: &str,
    work: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        RUN.fetch_add(1, Ordering::Relaxed)
    ));
    let io = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir_all(&dir).map_err(io)?;
    let result = paths::canonicalize(&dir)
        .map_err(io)
        .and_then(|real| work(&real));
    // Best effort: a leftover temporary directory does not affect the result.
    drop(std::fs::remove_dir_all(&dir));
    result
}

/// Each process parses the whole program again, so a few documents are not worth one more.
const FILES_PER_PROCESS: usize = 50;
/// Each process holds the whole program in memory: on two large projects, four took over 60% more
/// memory than two and were at most 0.3 s faster.
const MOST_PROCESSES: usize = 2;

/// The files the checker reads over the disk: the documents' texts, the stand-ins, the
/// declarations and the content mapper's package, which serves the store it returns. It also
/// returns the declarations' paths.
fn layer(
    req: &CheckRequest<'_>,
    support: &Path,
    root: &Path,
    overlay: &Path,
    paths: &[PathBuf],
) -> Result<(Layer, PathBuf, Vec<PathBuf>), String> {
    let mut layer = Layer {
        files: req.env.replaced.iter().cloned().collect(),
        links: Vec::new(),
    };
    // A document of a replaced file has the replaced text, as the host reads it.
    for (i, path) in paths.iter().enumerate() {
        layer.files.insert(path.clone(), req.text(i).to_owned());
    }
    layer.files.extend(
        req.stand_ins(root)
            .map(|(path, stand_in)| (path, stand_in.text.clone())),
    );
    let store = support.join("projections.json");
    if let Some(binary) = &req.env.content_mapper {
        let package = mapped::write_mapper(req, binary, support, &store, root, paths)?;
        // The overlay tsconfigs, beside the project's, resolve the package from its directory.
        layer
            .links
            .push((root.join("node_modules").join(MAPPER_PACKAGE), package));
    }
    let declarations: Vec<PathBuf> = req
        .env
        .declarations
        .iter()
        .map(|(name, text)| {
            let path = overlay.join(name);
            layer.files.insert(path.clone(), (*text).to_owned());
            path
        })
        .collect();
    Ok((layer, store, declarations))
}

/// What native TypeScript adds to a finding in code a content mapper synthesized.
pub(super) const VIRTUAL_CODE: &str =
    "This location is in virtual code produced by the content mapper";

/// Each document's index by its path, the first of a path given twice.
fn path_index(paths: &[PathBuf]) -> HashMap<&Path, usize> {
    (paths.iter().enumerate().rev())
        .map(|(file, path)| (path.as_path(), file))
        .collect()
}

/// The document and byte range of a diagnostic in the document `index` names, whose texts
/// `lines` index as TypeScript counts lines.
pub(super) fn located(
    d: &rsvelte_typescript_api::Diagnostic,
    index: &HashMap<&Path, usize>,
    lines: &[LineIndex],
    syntactic: bool,
) -> Option<TypeScriptDiagnostic> {
    let file = *index.get(d.file_name.as_deref()?)?;
    let offset = |p: Option<Position>| {
        let p = p?;
        lines[file].offset(p.line + 1, p.character)
    };
    let message = d.flattened_message();
    // A finding in synthesized code carries its position in the generated text, beside this note.
    let synthesized = message.contains(VIRTUAL_CODE);
    let span = offset(d.start_position)
        .zip(offset(d.end_position))
        .filter(|(start, end)| start <= end && !synthesized)
        .map(|(start, end)| Span::new(start, end));
    Some(TypeScriptDiagnostic {
        file,
        code: d.code,
        message,
        span,
        synthesized: d.start_position.filter(|_| synthesized),
        syntactic,
    })
}

/// Drops from `external` each component an import of a typed document loads, as `modules` say,
/// and the store in which those left read as untyped JavaScript, where `store` does not say so;
/// `kind` says which JavaScript is untyped.
fn untyped_store(
    req: &CheckRequest<'_>,
    (root, paths, kind): (&Path, &[PathBuf], UntypedJavaScript),
    modules: &Modules,
    external: &mut HashSet<PathBuf>,
    store: &Path,
) -> Result<Option<PathBuf>, String> {
    if kind != UntypedJavaScript::Unselected {
        untyped::drop_loaded(req, paths, modules, external);
    }
    let all = kind == UntypedJavaScript::All;
    let untyped = mapped::untyped_store(req, root, paths, (external, all), store.to_owned())?;
    Ok((untyped != store).then_some(untyped))
}

/// Per document at `paths`, whether TypeScript does not load it: the check's program holds
/// `loaded`, and `untyped` says which TypeScript would not load. A document the program does not
/// reach at all is one the run was given, which svelte-check checks as a root.
fn unloaded(
    paths: &[PathBuf],
    loaded: &[&Path],
    untyped: &UntypedDocuments,
    reached: &HashSet<PathBuf>,
) -> Vec<bool> {
    let loaded: HashSet<&Path> = loaded.iter().copied().collect();
    (paths.iter())
        .map(|path| untyped.unloaded(path, reached) || !loaded.contains(path.as_path()))
        .collect()
}

/// The check's project, opened with `config`, with `files` cut to those its program loads: an
/// untyped projection imports nothing, so what only such a document imports is not loaded.
fn open_loaded(
    session: &mut Session,
    config: &Path,
    layer: &Layer,
    files: &mut Vec<&Path>,
) -> Result<(Project, Duration), String> {
    let opening = Instant::now();
    let project = (session.open(&[config], layer)?.into_iter().next())
        .ok_or("the checker opened no project")?;
    let open = opening.elapsed();
    let program: HashSet<PathBuf> = session.source_file_names(&project)?.into_iter().collect();
    files.retain(|file| program.contains(*file));
    Ok((project, open))
}

/// `File '{0}' not found.`
const FILE_NOT_FOUND: u32 = 6053;

/// A diagnostic outside every document, such as one in tsconfig.json, fails the whole check.
fn unlocated(checker: &TypeChecker, d: &rsvelte_typescript_api::Diagnostic) -> String {
    let at = d
        .file_name
        .as_ref()
        .map_or_else(String::new, |f| format!("{}: ", f.display()));
    format!(
        "{checker}: {at}error TS{}: {}",
        d.code,
        d.flattened_message()
    )
}

mod base;
mod declared;
mod mapped;
mod overlay;
mod project;
mod script_module;
mod selection;
mod shares;
mod untyped;
pub(crate) use mapped::ContentMappedInput;
pub(crate) use project::Listed;
pub(crate) use untyped::{CheckedImport, checked_imports};
