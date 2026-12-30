//! The files of a project, as the checker reaches them from its tsconfig: opening the project
//! expands `files`, `include` and `exclude`, counts a mapped language's extension once its
//! content mapper's package resolves, and follows every import, so rsvelte never matches the
//! patterns or resolves a module itself.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rsvelte_kernel::computation::registry::Project;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_typescript_api::{Layer, Session};

use super::base::Opened;
use super::mapped::{normalized, package_json, write_declared, write_files};
use super::package_imports::{self, Reading, WriteOptions};
use super::{OVERLAY, OVERLAY_CONFIG, declared, in_temporary_directory, untyped};
use crate::check::{MappedLanguage, Tsc, TypeScriptEnv};

impl Tsc {
    /// Every file of the tsconfig's program that svelte-check reports, with the files of each of
    /// `languages`, and the errors of the tsconfig, as svelte-check reports them.
    ///
    /// # Errors
    ///
    /// The check names no tsconfig, the checker cannot run, or it rejects the tsconfig.
    pub(crate) fn project_files(&self, languages: &[MappedLanguage]) -> Result<Project, String> {
        let config = self.tsconfig.as_ref().ok_or(
            "a project check needs a tsconfig: `tsconfig.json` beside the options, such as in \
                 the current directory, or `tsconfig` in the options of `typescript.check`",
        )?;
        let config = rsvelte_kernel::source::paths::canonicalize(config)
            .map_err(|e| format!("{}: {e}", config.display()))?;
        *(self.languages.lock()).unwrap_or_else(std::sync::PoisonError::into_inner) =
            languages.iter().filter_map(|l| l.env.clone()).collect();
        in_temporary_directory("rsvelte-project", |dir| {
            root_files(self, &config, languages, dir)
        })
    }

    /// The envs of the languages the project's listing named.
    pub(crate) fn languages(&self) -> Vec<Arc<TypeScriptEnv>> {
        (self.languages.lock())
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

fn root_files(
    tsc: &Tsc,
    config: &Path,
    languages: &[MappedLanguage],
    dir: &Path,
) -> Result<Project, String> {
    let io = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    // The checker names the project by its real path, such as `/private/var` for `/var`.
    let dir = &rsvelte_kernel::source::paths::canonicalize(dir).map_err(|e| io(dir, e))?;
    let root = config.parent().ok_or("a tsconfig has a directory")?;
    let mut layer = Layer::default();
    for (i, language) in languages.iter().enumerate() {
        let name = mapper_package(i);
        let package = dir.join(&name);
        std::fs::create_dir_all(&package).map_err(|e| io(&package, e))?;
        let manifest = package.join("package.json");
        std::fs::write(&manifest, package_json(&name, &language.content_mapper))
            .map_err(|e| io(&manifest, e))?;
        layer
            .links
            .push((root.join("node_modules").join(&name), package));
    }
    // The check checks this project where it adds nothing to it, so it is at the path of the
    // check's tsconfig, and a finding names the same project.
    let overlay_path = root.join(OVERLAY_CONFIG);
    let overlay = overlay_config(config, languages, None);
    layer.files.insert(overlay_path.clone(), overlay);
    // The check asks the probe about the JavaScript components of a language. A second project in
    // the snapshot costs little; a snapshot of its own parses the default libraries again.
    let probe = (!languages.is_empty()).then(|| untyped::probe(root, &root.join(OVERLAY), config));
    layer.files.extend(probe.iter().flatten().cloned());
    // In the directory the check's processes run in, since the check goes on in this one.
    let mut session = tsc.checker.session(root)?;
    let opening = Instant::now();
    let mut configs = vec![overlay_path.as_path()];
    configs.extend(probe.iter().map(|[.., (config, _)]| config.as_path()));
    let opened = declared::open(
        &mut session,
        &configs,
        &mut layer,
        &|path| reads_declaration(path, languages),
        &|files| overlay_config(config, languages, Some((files, &|_| ()))),
    )?;
    let envs = || {
        languages
            .iter()
            .filter_map(|language| language.env.as_ref())
    };
    let reading = Reading {
        reader: &|file| envs().find_map(|env| env.reader(file).copied()),
        config: &|files, options| overlay_config(config, languages, Some((files, options))),
    };
    let (opened, crossing) =
        package_imports::open(&mut session, &configs, &mut layer, opened, &reading)?;
    let mut projects = opened.into_iter();
    let open = opening.elapsed();
    let project = projects.next().ok_or("the checker opened no project")?;
    // The tsconfig's own errors name it, and its paths, as svelte-check prints them; the overlay
    // rebases them, and `extends` hides some, such as an empty `files`. Without the mapped
    // languages it may have no inputs where the overlay has.
    let own = session.parse_config(config)?;
    let overlay_has_no_inputs =
        (project.errors.iter()).any(|error| error.is_error() && error.code == NO_INPUTS);
    let problems: Vec<_> = (own.errors.iter())
        .filter(|error| error.is_error())
        .filter(|error| error.code != NO_INPUTS || overlay_has_no_inputs)
        .map(|error| problem(error, config))
        .collect::<Result<_, _>>()?;
    // As svelte-check, a tsconfig with errors is reported instead of its program.
    let (files, opened) = if problems.is_empty() {
        let program = session.source_file_names(&project)?;
        let roots: HashSet<&Path> = project.root_files.iter().map(PathBuf::as_path).collect();
        let files = (program.iter())
            .map(|file| normalized(&root.join(file)))
            .filter(|file| reported(file, languages, own.skip_lib_check))
            .filter(|file| roots.contains(file.as_path()) || !reads_declaration(file, languages))
            .filter(|file| !declared::is_source(file))
            .collect();
        let mapped = (program.iter()).any(|file| Kind::of(file, languages) == Kind::Mapped);
        let opened = Opened {
            project,
            probe: projects.next(),
            program,
            crossing,
            projected: false,
        };
        (files, Some((opened, mapped)))
    } else {
        session.release(project.snapshot)?;
        (Vec::new(), None)
    };
    let listed = Listed {
        session,
        open,
        opened,
    };
    *tsc.listed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(listed);
    Ok(Project { files, problems })
}

/// The name of the mapper's package of the language at `index`.
fn mapper_package(index: usize) -> String {
    format!("rsvelte-project-mapper-{index}")
}

/// The tsconfig that lists the project of `config` with the files of `languages`, or with the
/// `given` root files and options over its own.
fn overlay_config(
    config: &Path,
    languages: &[MappedLanguage],
    given: Option<(&[PathBuf], WriteOptions<'_>)>,
) -> String {
    let mut w = StructuredDataWriter::new(false);
    w.begin_object()
        .key("extends")
        .write_string(&rsvelte_kernel::source::paths::typescript(config));
    w.key("compilerOptions")
        .begin_object()
        .key("noEmit")
        .write_boolean(true);
    if let Some((_, options)) = given {
        options(&mut w);
    }
    w.end_object();
    w.key("contentMappers").begin_array();
    for (i, language) in languages.iter().enumerate() {
        w.begin_object()
            .key("package")
            .write_string(&mapper_package(i))
            .key("extensions")
            .begin_array()
            .write_string(language.extension)
            .end_array();
        if let Some(env) = &language.env {
            w.key("options").begin_object();
            write_declared(&mut w, &env.declared);
            w.end_object();
        }
        w.end_object();
    }
    w.end_array();
    if let Some((files, _)) = given {
        write_files(&mut w, files);
    }
    w.end_object();
    w.finish()
}

/// What listing a project's files leaves for its check: the checker's process, how long it took
/// to open the project, and the project, unless its tsconfig has errors, with whether its program
/// holds a file of a mapped language.
pub(crate) struct Listed {
    pub(super) session: Session,
    pub(super) open: Duration,
    pub(super) opened: Option<(Opened, bool)>,
}

impl std::fmt::Debug for Listed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listed")
            .field("session", &self.session)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// How svelte-check (`language-server/src/svelte-check.ts`) tells which files of the program to
/// report, by what a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A file of a mapped language, such as a component: svelte-check holds a document for it.
    Mapped,
    /// `x.d.ts`, or a declaration of a file with an arbitrary extension, such as `x.d.svelte.ts`:
    /// TypeScript's `isDeclarationFileName`.
    Declaration,
    /// `.js`, `.cjs` or `.mjs`.
    JavaScript,
    /// Any other file, such as `.ts` or `.json`.
    Other,
}

impl Kind {
    fn of(file: &Path, languages: &[MappedLanguage]) -> Self {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if languages.iter().any(|l| name.ends_with(l.extension)) {
            Self::Mapped
        } else if [".d.ts", ".d.mts", ".d.cts"]
            .iter()
            .any(|e| name.ends_with(e))
            || name.ends_with(".ts") && name.contains(".d.")
        {
            Self::Declaration
        } else if [".js", ".cjs", ".mjs"].iter().any(|e| name.ends_with(e)) {
            Self::JavaScript
        } else {
            Self::Other
        }
    }
}

/// Whether svelte-check reports `file`. TypeScript skips a default library under
/// `skipDefaultLibCheck` itself, so that part of the rule needs no port.
fn reported(file: &Path, languages: &[MappedLanguage], skip_lib_check: bool) -> bool {
    let directories: Vec<&std::ffi::OsStr> = (file.parent().into_iter())
        .flat_map(Path::components)
        .map(std::path::Component::as_os_str)
        .collect();
    let in_node_modules = directories.iter().any(|d| *d == "node_modules");
    match Kind::of(file, languages) {
        // The language server skips a document in a package, unless in Sapper's `src/node_modules`.
        Kind::Mapped => {
            !in_node_modules
                || (directories.windows(2))
                    .any(|pair| pair[0] == "src" && pair[1] == "node_modules")
        }
        Kind::Declaration => !skip_lib_check,
        Kind::JavaScript => !in_node_modules,
        Kind::Other => true,
    }
}

/// Whether an import of `file` reads the declaration beside it, so svelte-check loads `file` only
/// where the tsconfig selects it.
fn reads_declaration(file: &Path, languages: &[MappedLanguage]) -> bool {
    (languages.iter())
        .filter_map(|language| language.env.as_ref())
        .any(|env| env.reads_declaration(file))
}

/// "No inputs were found in config file".
const NO_INPUTS: u32 = 18003;

/// A tsconfig error in the file that has it, else at the start of `config`, as svelte-check
/// places it.
fn problem(
    error: &rsvelte_typescript_api::Diagnostic,
    config: &Path,
) -> Result<(PathBuf, Diagnostic), String> {
    let message = error.flattened_message();
    let diagnostic = |span| Diagnostic::error(format!("TS{}", error.code), message.clone(), span);
    let (Some(file), Some(start), Some(end)) = (
        error.file_name.as_deref(),
        error.start_position,
        error.end_position,
    ) else {
        return Ok((config.to_owned(), diagnostic(Span::new(0, 0))));
    };
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let lines = LineIndex::with_breaks(&text, LineBreaks::Ecmascript);
    let offset = |p: rsvelte_typescript_api::Position| {
        lines.offset(p.line + 1, p.character).ok_or_else(|| {
            format!(
                "the checker places TS{} at {}:{}:{}, which does not exist",
                error.code,
                file.display(),
                p.line + 1,
                p.character + 1
            )
        })
    };
    let span = Span::new(offset(start)?, offset(end)?);
    Ok((file.to_owned(), diagnostic(span)))
}

#[cfg(test)]
mod tests;
