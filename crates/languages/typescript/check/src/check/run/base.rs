//! The project the tsconfig describes, as the overlay keeps it: its roots, its `paths`, its
//! options for untyped JavaScript, and what only an import reaches.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{Layer, Project, Session};

use super::declared;
use super::package_imports::{self, Reading, WriteOptions};
use super::selection::{self, Selected};
use super::shares::Modules;
use super::untyped::{self, UntypedJavaScript};
use crate::check::CheckRequest;

/// What the overlay keeps of the project its tsconfig describes.
#[derive(Default)]
pub(crate) struct BaseProject {
    /// The root files, as the tsconfig selects them, components included.
    pub(super) roots: Vec<PathBuf>,
    /// `compilerOptions.paths`, which the overlay's own `paths` would otherwise replace.
    pub(super) paths: Vec<(String, Vec<PathBuf>)>,
    /// Which imports of JavaScript the options make untyped.
    pub(super) untyped: UntypedJavaScript,
    /// Whether an untyped import is an error, as `noImplicitAny` says.
    pub(super) reports_untyped: bool,
    /// Whether modules resolve as `node16` or `nodenext` do.
    pub(super) node_resolution: bool,
    /// Whether the file layer holds a declaration of a script module, such as `x.d.svelte.ts`.
    pub(super) script_modules: bool,
    /// What the project the tsconfig selects holds beyond its roots, and of the JavaScript
    /// documents where a package's JavaScript is untyped, those a search of `node_modules`
    /// found.
    pub(super) selected: Selected,
    /// The modules the documents' imports read, as the selection's project resolves them, where
    /// a package's component reads as untyped and the project holds every document that imports.
    pub(super) modules: Option<Modules>,
}

/// The project the tsconfig selects, components included, in a snapshot the checker holds.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(super) project: Project,
    /// The project of the untyped probes, in the same snapshot.
    pub(super) probe: Option<Project>,
    /// The files of the project's program.
    pub(super) program: Vec<PathBuf>,
    /// The components that `imports` take from another package.
    pub(super) crossing: Vec<PathBuf>,
    /// Whether it reads the documents as the check does, so that it answers what the import at a
    /// position of a projection reads.
    pub(super) projected: bool,
}

/// The run's documents, as the project of a tsconfig is asked about them.
#[derive(Clone, Copy)]
pub(super) struct Asked<'a> {
    pub(super) req: &'a CheckRequest<'a>,
    /// The tsconfig, and the directory of what rsvelte adds beside it.
    pub(super) base: &'a Path,
    pub(super) overlay: &'a Path,
    /// The JavaScript documents, which a search of `node_modules` may find.
    pub(super) javascript: &'a HashSet<PathBuf>,
    pub(super) paths: &'a [PathBuf],
}

/// The project of the tsconfig, as the listing `opened` it, where that can say it, with the
/// project the check may check where it adds nothing: one whose program holds no `mapped` file.
/// The checker frees the listing's snapshot unless that project is returned.
pub(super) fn listed_project(
    session: &mut Session,
    asked: Asked<'_>,
    (opened, mapped): (Opened, bool),
    layer: &mut Layer,
) -> Result<(Option<BaseProject>, Option<Project>), String> {
    let mapped = mapped || asked.req.mapped_files.iter().any(Option::is_some);
    let own = if as_listed(asked.req, &opened.project, mapped) {
        described(session, asked, &opened, layer)?
    } else {
        None
    };
    // The listing projects a component as its file alone says, so only a project without one
    // reads as the check's.
    if own.is_some() && !mapped {
        return Ok((own, Some(opened.project)));
    }
    session.release(opened.project.snapshot)?;
    Ok((own, None))
}

/// Whether the `listed` project imports what the check's documents do: it read each file from the
/// disk, with the script of one that is not checked, and a component that is read by its
/// declaration at a path the check may not hold.
fn as_listed(req: &CheckRequest<'_>, listed: &Project, mapped: bool) -> bool {
    let from_disk = || req.from_disk.iter().all(|from_disk| *from_disk);
    let sources = || {
        listed
            .root_files
            .iter()
            .any(|root| declared::is_source(root))
    };
    req.stand_ins.is_empty() && (!mapped || from_disk() && !sources())
}

/// The project of the tsconfig, opened with the projections in `store`.
pub(super) fn base_project(
    session: &mut Session,
    asked: Asked<'_>,
    store: &Path,
    layer: &mut Layer,
) -> Result<BaseProject, String> {
    let opened = open(session, asked, store, layer)?;
    let own = described(session, asked, &opened, layer)?;
    session.release(opened.project.snapshot)?;
    own.ok_or_else(|| "the selection holds no projection".to_owned())
}

fn open(
    session: &mut Session,
    asked: Asked<'_>,
    store: &Path,
    layer: &mut Layer,
) -> Result<Opened, String> {
    let Asked { req, base, .. } = asked;
    let root = base.parent().ok_or("a tsconfig has a directory")?;
    let selection = selection::config(req, root, base, store, None);
    layer.files.extend([selection.clone()]);
    let probe = (!asked.javascript.is_empty()).then(|| untyped::probe(root, asked.overlay, base));
    layer.files.extend(probe.iter().flatten().cloned());
    let mut configs = vec![selection.0.as_path()];
    configs.extend(probe.iter().map(|[.., (config, _)]| config.as_path()));
    // One snapshot holds both projects.
    let declared = |path: &Path| req.env.reads_declaration(path);
    let config = |files: &[PathBuf], options: WriteOptions<'_>| {
        selection::config(req, root, base, store, Some((files, options))).1
    };
    let opened = declared::open(session, &configs, layer, &declared, &|files| {
        config(files, &|_| ())
    })?;
    let reading = Reading {
        reader: &|file| req.env.reader(file).copied(),
        config: &config,
    };
    let (opened, crossing) = package_imports::open(session, &configs, layer, opened, &reading)?;
    let mut projects = opened.into_iter();
    let project = projects.next().ok_or("the checker opened no project")?;
    Ok(Opened {
        program: session.source_file_names(&project)?,
        project,
        probe: projects.next(),
        crossing,
        projected: true,
    })
}

/// What the overlay keeps of the `opened` project; `None` where only a project that holds the
/// projections can say it.
fn described(
    session: &mut Session,
    asked: Asked<'_>,
    opened: &Opened,
    layer: &mut Layer,
) -> Result<Option<BaseProject>, String> {
    let Asked {
        req,
        javascript,
        paths,
        ..
    } = asked;
    let project = &opened.project;
    let reached = selection::reached(project, &opened.program);
    let packaged = untyped::packaged(req, &reached, javascript);
    let (untyped, reports_untyped) = if javascript.is_empty() && packaged.is_empty() {
        (UntypedJavaScript::None, false)
    } else {
        probed(session, asked, opened, layer)?
    };
    let documents = javascript.iter().filter(|path| reached.contains(*path));
    // TypeScript loads a package's JavaScript only where `allowJs` and `maxNodeModuleJsDepth` let
    // it, as the probe says.
    let mut external = match untyped {
        UntypedJavaScript::Unselected | UntypedJavaScript::All => {
            documents.chain(&packaged).cloned().collect()
        }
        UntypedJavaScript::Packages => {
            selection::searched(session, project, documents.chain(&packaged))?
        }
        UntypedJavaScript::None => selection::searched(session, project, documents)?,
    };
    if untyped == UntypedJavaScript::None && !external.is_empty() {
        if !opened.projected {
            return Ok(None);
        }
        let roots: HashSet<&Path> = project.root_files.iter().map(PathBuf::as_path).collect();
        let depth = (&external, project.node_module_javascript_depth);
        external = untyped::beyond_depth(req, (session, project), paths, &roots, depth)?;
    }
    if matches!(
        untyped,
        UntypedJavaScript::None | UntypedJavaScript::Packages
    ) {
        // An import by `imports` is no search of `node_modules`.
        for path in &opened.crossing {
            external.remove(path);
        }
        let loaded = reached.difference(&external);
        let loaded = loaded.chain(&project.root_files).cloned().collect();
        let resolver = Some(untyped::Resolver {
            session: &mut *session,
            project,
            projected: opened.projected,
        });
        if !untyped::drop_imported(req, resolver, paths, loaded, &mut external)? {
            return Ok(None);
        }
    }
    let selected = Selected { reached, external };
    // Where all JavaScript is untyped, a document with imports is rarely one of its importers, so
    // the check resolves them as it goes, as it does where this project cannot.
    let known = opened.projected && untyped != UntypedJavaScript::All;
    let modules = if known && !selected.external.is_empty() {
        resolved(session, project, &selected, (req, paths, javascript))?
    } else {
        None
    };
    Ok(Some(BaseProject {
        roots: project.root_files.clone(),
        paths: project.paths.clone(),
        untyped,
        reports_untyped,
        node_resolution: project.node_resolution,
        script_modules: false,
        selected,
        modules,
    }))
}

/// What the probes say, in the snapshot of `opened` or, where it holds none, in one of their own.
fn probed(
    session: &mut Session,
    Asked { base, overlay, .. }: Asked<'_>,
    opened: &Opened,
    layer: &mut Layer,
) -> Result<(UntypedJavaScript, bool), String> {
    if let Some(probe) = &opened.probe {
        return untyped::reported(session, probe, overlay);
    }
    let root = base.parent().ok_or("a tsconfig has a directory")?;
    let probe = untyped::probe(root, overlay, base);
    let config = probe[5].0.clone();
    layer.files.extend(probe);
    let opened = session.open(&[config.as_path()], layer)?;
    let probe = opened.first().ok_or("the checker opened no probe")?;
    let said = untyped::reported(session, probe, overlay)?;
    session.release(probe.snapshot)?;
    Ok(said)
}

/// The modules each typed document's imports read in `project`, the selection's, so that the
/// check knows its untyped components before it checks; `None` where a document with imports is
/// not in the project, which then holds no answer for it.
fn resolved(
    session: &mut Session,
    project: &Project,
    selected: &Selected,
    (req, paths, javascript): (&CheckRequest<'_>, &[PathBuf], &HashSet<PathBuf>),
) -> Result<Option<Modules>, String> {
    let roots: HashSet<&Path> = project.root_files.iter().map(PathBuf::as_path).collect();
    let held = |path: &PathBuf| roots.contains(path.as_path()) || selected.reached.contains(path);
    let mut modules = Vec::new();
    for (file, path) in paths.iter().enumerate() {
        if req.imports[file].is_empty() {
            continue;
        }
        if !held(path) {
            return Ok(None);
        }
        let read = untyped::modules(req, session, project, paths, file, Some(javascript))?;
        if !read.is_empty() {
            modules.push((file, read));
        }
    }
    Ok(Some(modules))
}
