//! The project the tsconfig describes, as the overlay keeps it: its roots, its `paths`, its
//! options for untyped JavaScript, and what only an import reaches.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rsvelte_typescript_api::{Layer, Session};

use super::selection::{self, Selected};
use super::untyped::{self, UntypedJavaScript};
use crate::check::CheckRequest;

/// What the overlay keeps of the project its tsconfig describes.
#[derive(Default)]
pub(crate) struct BaseProject {
    /// The root files, as the tsconfig selects them, components included.
    pub(super) roots: Vec<PathBuf>,
    /// `compilerOptions.paths`, which the overlay's own `paths` would otherwise replace.
    pub(super) paths: Vec<(String, Vec<PathBuf>)>,
    /// Which imports of JavaScript the options make untyped. Without a tsconfig,
    /// `noImplicitAny` is off and such an import stays quiet.
    pub(super) untyped: UntypedJavaScript,
    /// Whether modules resolve as `node16` or `nodenext` do.
    pub(super) node_resolution: bool,
    /// Whether the file layer holds a declaration of a script module, such as `x.d.svelte.ts`.
    pub(super) script_modules: bool,
    /// What the project the tsconfig selects holds beyond its roots, and of the JavaScript
    /// documents where a package's JavaScript is untyped, those a search of `node_modules`
    /// found.
    pub(super) selected: Selected,
}

/// The project of the tsconfig `base`, whose `javascript` documents a search of `node_modules`
/// may find.
pub(super) fn base_project(
    session: &mut Session,
    base: Option<&Path>,
    req: &CheckRequest<'_>,
    (overlay, store): (&Path, &Path),
    javascript: &HashSet<PathBuf>,
    layer: &mut Layer,
) -> Result<BaseProject, String> {
    let Some(base) = base else {
        return Ok(BaseProject::default());
    };
    let root = base.parent().ok_or("a tsconfig has a directory")?;
    // Without a content-mapped document the tsconfig's own project is the selection's.
    let selection = (req.env.content_mapper.is_some() && !req.mapped_extensions().is_empty())
        .then(|| selection::config(req, root, base, store));
    layer.files.extend(selection.iter().cloned());
    let probe = (!javascript.is_empty()).then(|| untyped::probe(root, overlay, base));
    layer.files.extend(probe.iter().flatten().cloned());
    let mut configs = vec![base];
    configs.extend(selection.iter().map(|(config, _)| config.as_path()));
    configs.extend(probe.iter().map(|[.., (config, _)]| config.as_path()));
    // One snapshot holds every project.
    let mut projects = session.open(&configs, layer)?.into_iter();
    let project = projects.next().ok_or("the checker opened no project")?;
    let selection = match selection {
        Some(_) => Some(projects.next().ok_or("the checker opened no selection")?),
        None => None,
    };
    let untyped = match projects.next() {
        Some(probe) => untyped::reported(session, &probe, overlay)?,
        None => UntypedJavaScript::None,
    };
    let ask = (untyped == UntypedJavaScript::Packages).then_some(javascript);
    let selection_project = selection.as_ref().unwrap_or(&project);
    let mut selected = selection::selected(session, selection_project, ask)?;
    let packaged = untyped::packaged(req, &selected.reached, javascript);
    // The probe is opened only where a JavaScript file may be imported.
    let untyped = if probe.is_none() && !packaged.is_empty() {
        let probe = untyped::probe(root, overlay, base);
        let config = probe[5].0.clone();
        layer.files.extend(probe);
        let opened = session.open(&[config.as_path()], layer)?;
        let probe = opened.first().ok_or("the checker opened no probe")?;
        let untyped = untyped::reported(session, probe, overlay)?;
        session.release(probe.snapshot)?;
        untyped
    } else {
        untyped
    };
    // TypeScript loads a package's JavaScript only where `allowJs` and `maxNodeModuleJsDepth` let
    // it, as the probe says.
    if untyped != UntypedJavaScript::None {
        for path in packaged {
            if session.from_external_library(selection_project, &path)? == Some(true) {
                selected.external.insert(path);
            }
        }
    }
    session.release(project.snapshot)?;
    Ok(BaseProject {
        roots: selection.map_or(project.root_files, |selection| selection.root_files),
        paths: project.paths,
        untyped,
        node_resolution: project.node_resolution,
        script_modules: false,
        selected,
    })
}
