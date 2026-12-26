//! The quick fixes that silence a compiler warning with a `svelte-ignore` comment, as the official
//! Svelte language server offers them.

use std::collections::HashMap;

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_editor::ignore;
use tower_lsp_server::gen_lsp_types::{
    Code, CodeAction, CodeActionKind, CodeActionResponse, Diagnostic, DiagnosticSeverity, Position,
    Range, TextEdit, Uri, WorkspaceEdit,
};

use super::Svelte;
use crate::release::language_server::convert;

impl Svelte {
    /// A fix for each of `diagnostics` that is a compiler warning of the open component `uri`.
    pub(super) fn ignore_fixes(
        &self,
        uri: &Uri,
        diagnostics: &[Diagnostic],
        only: Option<&[CodeActionKind]>,
    ) -> Vec<CodeActionResponse> {
        if !super::asks_for(only, &CodeActionKind::QuickFix)
            || !self.plugins.borrow().svelte.code_actions.enable
        {
            return Vec::new();
        }
        // `rsvelte typecheck` names the compiler's warnings by their codes, and TypeScript's by
        // numbers.
        let warnings: Vec<(&Diagnostic, &str)> = (diagnostics.iter())
            .filter_map(|diagnostic| match (&diagnostic.code, &diagnostic.source) {
                (Some(Code::String(code)), Some(source))
                    if source == "rsvelte"
                        && diagnostic.severity != Some(DiagnosticSeverity::Error) =>
                {
                    Some((diagnostic, code.as_str()))
                }
                _ => None,
            })
            .collect();
        if warnings.is_empty() {
            return Vec::new();
        }
        self.answer(uri, |component, text| {
            let lines = convert::lines(text);
            (warnings.into_iter())
                .filter_map(|(diagnostic, code)| {
                    let start = diagnostic.range.start;
                    let end = diagnostic.range.end;
                    let start = lines.offset(start.line + 1, start.character)?;
                    let end = lines.offset(end.line + 1, end.character)?;
                    let (at, comment) =
                        ignore::svelte_ignore(component, text, Span::new(start, end), code)?;
                    let line = convert::range(&lines, Span::new(at, at)).start.line;
                    let edit = TextEdit::new(
                        Range::new(Position::new(line, 0), Position::new(line, 0)),
                        comment,
                    );
                    Some(
                        CodeAction {
                            title: format!("(svelte) Disable {code} for this line"),
                            kind: Some(CodeActionKind::QuickFix),
                            diagnostics: Some(vec![diagnostic.clone()]),
                            edit: Some(WorkspaceEdit {
                                changes: Some(HashMap::from([(uri.clone(), vec![edit])])),
                                ..WorkspaceEdit::default()
                            }),
                            ..CodeAction::default()
                        }
                        .into(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
    }
}
