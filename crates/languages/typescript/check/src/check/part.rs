//! What a check prepares of one document.

use std::path::PathBuf;
use std::sync::Arc;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Part, TaskOutput};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;

use super::findings::finding;
use super::{
    Check, Prepared, StandIn, StandInPart, TypeScriptDocument, TypeScriptEnv, TypeScriptStandIn,
    TypeScriptView, render_findings, reported_lines,
};

impl Check {
    /// What the run checks of a document, or what an import of it reads. `checks`: whether a
    /// checker is there to run. `workspace` is the directory svelte-check would run in.
    pub(super) fn part(
        &self,
        context: &DocumentContext<'_>,
        out: &mut TaskOutput,
        checks: bool,
        workspace: impl FnOnce() -> Option<PathBuf>,
    ) -> Option<Part> {
        let language = || self.language_diagnostics(context, workspace);
        match context.facet::<TypeScriptView>()? {
            Err(d) => {
                out.findings.extend(language());
                out.diagnostics.push(d.clone());
                self.stand_in(context, false, None, checks)
            }
            Ok(TypeScriptDocument::Unchecked { env }) => {
                out.findings.extend(language());
                out.file(
                    "json",
                    render_findings::<&str>(
                        context.lines(reported_lines(context.document.file_path())),
                        &[],
                    ),
                );
                self.stand_in(context, true, env.as_ref(), checks)
            }
            Ok(TypeScriptDocument::Rejected {
                message,
                span,
                javascript,
                env,
            }) => {
                out.findings.extend(language());
                out.file(
                    "json",
                    render_findings(
                        context.lines(reported_lines(context.document.file_path())),
                        &[(*span, -1, message.clone())],
                    ),
                );
                out.findings.push(finding(*span, -1, message.clone()));
                self.stand_in(context, *javascript, env.as_ref(), checks)
            }
            Ok(TypeScriptDocument::Checked(_)) if !checks => {
                out.diagnostics.push(Diagnostic::error(
                    "check_unconfigured",
                    format!("{} needs a tsc executable", self.identifier),
                    Span::new(0, 0),
                ));
                None
            }
            Ok(TypeScriptDocument::Checked(document)) => Some(Box::new(Prepared {
                path: context.document.file_path().to_string_lossy().into_owned(),
                source_text: context.source_text().to_owned(),
                on_disk: context.document.on_disk,
                document: Arc::clone(document),
                language: language(),
            })),
        }
    }

    /// The stand-in of a document the view does not check, `javascript` and the language's `env`
    /// as the view says.
    fn stand_in(
        &self,
        context: &DocumentContext<'_>,
        javascript: bool,
        env: Option<&Arc<TypeScriptEnv>>,
        checks: bool,
    ) -> Option<Part> {
        if !checks {
            return None;
        }
        // A language's own stand-in serves every check, so the project-wide check resolves an
        // unchecked component as the language's own check does.
        let text = context
            .facet::<TypeScriptStandIn>()
            .and_then(Clone::clone)
            .or_else(|| self.stand_in.map(str::to_owned))?;
        Some(Box::new(StandInPart {
            path: context.document.file_path().to_string_lossy().into_owned(),
            stand_in: StandIn {
                text,
                javascript,
                extension: env.and_then(|env| env.mapped_extension),
            },
            env: env.cloned(),
        }))
    }
}
