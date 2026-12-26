//! The diagnostics of a document's own language, which a check reports beside TypeScript's.

use std::path::{Component, Path, PathBuf};

use rsvelte_kernel::computation::database::{DocumentContext, Facet};
use rsvelte_kernel::diagnostics::{Diagnostic, Finding};

use super::Check;

/// The diagnostics of a document's own language, such as its compiler's, which a check reports
/// before its findings in a document the checker loads under the project's directory.
#[derive(Debug)]
pub struct LanguageDiagnostics;

impl Facet for LanguageDiagnostics {
    type Output = Vec<Diagnostic>;

    const NAME: &'static str = "ts.language_diagnostics";
}

impl Check {
    /// The document's [`LanguageDiagnostics`] as findings about it, where the check reports them:
    /// svelte-check compiles only the files it finds under its workspace: the tsconfig's directory
    /// here, else the current one.
    pub(super) fn language_diagnostics(
        &self,
        context: &DocumentContext<'_>,
        workspace: impl FnOnce() -> Option<PathBuf>,
    ) -> Vec<Finding> {
        if !self.languages {
            return Vec::new();
        }
        let Some(found) = context
            .facet::<LanguageDiagnostics>()
            .filter(|f| !f.is_empty())
        else {
            return Vec::new();
        };
        if !workspace().is_some_and(|root| in_workspace(context.document.file_path(), &root)) {
            return Vec::new();
        }
        let finding = |diagnostic: &Diagnostic| Finding {
            diagnostic: diagnostic.clone(),
            fix: Vec::new(),
        };
        found.iter().map(finding).collect()
    }

    /// The directory svelte-check would run in.
    pub(super) fn workspace(&self) -> Option<PathBuf> {
        let config = self.tsc.as_ref().and_then(|tsc| tsc.tsconfig.as_deref());
        let root = config
            .and_then(Path::parent)
            .filter(|root| !root.as_os_str().is_empty());
        rsvelte_kernel::source::paths::canonicalize(root.unwrap_or_else(|| Path::new("."))).ok()
    }
}

/// Whether svelte-check finds `path` under `root`: in no `node_modules` and no directory whose
/// name starts with a dot.
fn in_workspace(path: &Path, root: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(root) else {
        return false;
    };
    let mut directories = inside.parent().into_iter().flat_map(Path::components);
    !directories.any(|c| match c {
        Component::Normal(name) => {
            name == "node_modules" || name.as_encoded_bytes().starts_with(b".")
        }
        _ => true,
    })
}
