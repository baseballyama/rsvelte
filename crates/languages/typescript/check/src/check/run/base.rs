//! The project the tsconfig describes, as the overlay keeps it: its roots, its `paths`, its
//! options for untyped JavaScript, and what only an import reaches.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{Layer, Project, Session};

use super::declared;
use super::package_imports::{self, Files, Paths};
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

/// The project of the tsconfig `base`, whose `javascript` documents a search of `node_modules`
/// may find.
pub(super) fn base_project(
    session: &mut Session,
    base: Option<&Path>,
    req: &CheckRequest<'_>,
    (overlay, store): (&Path, &Path),
    javascript: &HashSet<PathBuf>,
    paths: &[PathBuf],
    layer: &mut Layer,
) -> Result<BaseProject, String> {
    let Some(base) = base else {
        return Ok(BaseProject::default());
    };
    let root = base.parent().ok_or("a tsconfig has a directory")?;
    let selection = selection::config(req, root, base, store, None);
    layer.files.extend([selection.clone()]);
    let probe = (!javascript.is_empty()).then(|| untyped::probe(root, overlay, base));
    layer.files.extend(probe.iter().flatten().cloned());
    let mut configs = vec![selection.0.as_path()];
    configs.extend(probe.iter().map(|[.., (config, _)]| config.as_path()));
    // One snapshot holds both projects.
    let declared = |path: &Path| req.env.reads_declaration(path);
    let text = |files: &[PathBuf], paths: Option<&Paths>| {
        selection::config(req, root, base, store, Some((files, paths))).1
    };
    let opened = declared::open(session, &configs, layer, &declared, &|files| {
        text(files, None)
    })?;
    let importers: HashSet<&Path> = (paths.iter().zip(&req.imports))
        .filter(|(_, imports)| {
            (imports.iter()).any(|checked| checked.import.specifier.starts_with('#'))
        })
        .map(|(path, _)| path.as_path())
        .collect();
    let files = Files {
        import: &|file| importers.contains(file),
        mapped: &|file| req.env.reader(file).is_some(),
    };
    let (opened, crossing) =
        package_imports::open(session, &configs, layer, opened, &files, &|files, paths| {
            text(files, Some(paths))
        })?;
    let mut projects = opened.into_iter();
    let project = projects.next().ok_or("the checker opened no project")?;
    let (untyped, reports_untyped) = match projects.next() {
        Some(probe) => untyped::reported(session, &probe, overlay)?,
        None => (UntypedJavaScript::None, false),
    };
    let ask = (untyped == UntypedJavaScript::Packages).then_some(javascript);
    let mut selected = selection::selected(session, &project, ask)?;
    let packaged = untyped::packaged(req, &selected.reached, javascript);
    // The probe is opened only where a JavaScript file may be imported.
    let (untyped, reports_untyped) = if probe.is_none() && !packaged.is_empty() {
        let probe = untyped::probe(root, overlay, base);
        let config = probe[5].0.clone();
        layer.files.extend(probe);
        let opened = session.open(&[config.as_path()], layer)?;
        let probe = opened.first().ok_or("the checker opened no probe")?;
        let untyped = untyped::reported(session, probe, overlay)?;
        session.release(probe.snapshot)?;
        untyped
    } else {
        (untyped, reports_untyped)
    };
    // TypeScript loads a package's JavaScript only where `allowJs` and `maxNodeModuleJsDepth` let
    // it, as the probe says.
    if matches!(
        untyped,
        UntypedJavaScript::Unselected | UntypedJavaScript::All
    ) {
        let reached = |path: &&PathBuf| selected.reached.contains(*path);
        let unselected = javascript.iter().chain(&packaged).filter(reached).cloned();
        selected.external = unselected.collect();
    } else if untyped != UntypedJavaScript::None {
        for path in packaged {
            if session.from_external_library(&project, &path)? == Some(true) {
                selected.external.insert(path);
            }
        }
    }
    if untyped == UntypedJavaScript::None {
        let documents = (&selected, paths, javascript);
        let beyond = beyond_depth(req, session, &project, documents)?;
        selected.external.extend(beyond);
    }
    if matches!(
        untyped,
        UntypedJavaScript::None | UntypedJavaScript::Packages
    ) {
        // An import by `imports` is no search of `node_modules`.
        for path in &crossing {
            selected.external.remove(path);
        }
        let loaded = selected.reached.difference(&selected.external);
        let loaded = loaded.chain(&project.root_files).cloned().collect();
        let resolver = Some((&mut *session, &project));
        untyped::drop_imported(req, resolver, paths, loaded, &mut selected.external)?;
    }
    let resolve = (req, paths, javascript);
    // Where all JavaScript is untyped, a document with imports is rarely one of its importers, so
    // the check resolves them as it goes.
    let modules = if selected.external.is_empty() || untyped == UntypedJavaScript::All {
        None
    } else {
        resolved(session, &project, &selected, resolve)?
    };
    session.release(project.snapshot)?;
    Ok(BaseProject {
        roots: project.root_files,
        paths: project.paths,
        untyped,
        reports_untyped,
        node_resolution: project.node_resolution,
        script_modules: false,
        selected,
        modules,
    })
}

/// The JavaScript documents of packages, among those `selected` reached, that TypeScript finds
/// beyond the `maxNodeModuleJsDepth` of `project`, where `allowJs` loads JavaScript.
fn beyond_depth(
    req: &CheckRequest<'_>,
    session: &mut Session,
    project: &Project,
    (selected, paths, javascript): (&Selected, &[PathBuf], &HashSet<PathBuf>),
) -> Result<HashSet<PathBuf>, String> {
    let mut external = HashSet::new();
    for path in javascript
        .iter()
        .filter(|path| selected.reached.contains(*path))
    {
        if session.from_external_library(project, path)? == Some(true) {
            external.insert(path.clone());
        }
    }
    if external.is_empty() {
        return Ok(external);
    }
    let roots: HashSet<&Path> = project.root_files.iter().map(PathBuf::as_path).collect();
    let depth = (&external, project.node_module_javascript_depth);
    untyped::beyond_depth(req, (session, project), paths, &roots, depth)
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
