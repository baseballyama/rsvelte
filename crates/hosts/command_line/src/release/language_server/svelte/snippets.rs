//! The snippets of the official Svelte extension: code actions that surround a selection in a
//! component's markup with a block, and completions of `SvelteKit`'s exports in a script.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_editor::snippets;
use tower_lsp_server::gen_lsp_types::{
    CodeAction, CodeActionKind, CodeActionResponse, CompletionList, CompletionResponse,
    DocumentChange, OptionalVersionedTextDocumentIdentifier, Range, SnippetTextEdit, StringValue,
    TextDocumentEdit, TextDocumentIdentifier, TextDocumentPositionParams, TextEdit, Uri,
    WorkspaceEdit,
};

use super::Svelte;
use crate::release::language_server::convert;

/// Whether `uri` is a TypeScript file, or `false` for a JavaScript one; `None` for another file.
pub(super) fn script(uri: &str) -> Option<bool> {
    let extension = uri.rsplit_once('.')?.1;
    match extension {
        "ts" | "mts" | "cts" => Some(true),
        "js" | "mjs" | "cjs" => Some(false),
        _ => None,
    }
}

/// The kind of each action, which an editor lists among its refactors.
const KIND: CodeActionKind = CodeActionKind::RefactorRewrite;

impl Svelte {
    /// The `SvelteKit` exports to complete at `at`, where it is in an open script.
    pub(super) fn script_completion(
        &self,
        at: &TextDocumentPositionParams,
    ) -> Option<CompletionResponse> {
        let typescript = script(at.text_document.uri.as_str())?;
        let text = self.text(&at.text_document.uri)?;
        let lines = convert::lines(&text);
        let offset = lines.offset(at.position.line + 1, at.position.character)?;
        let items = snippets::in_script(&text, offset, typescript);
        Some(CompletionResponse::from(CompletionList {
            is_incomplete: false,
            items: (items.into_iter())
                .map(|item| super::completion::completion_item(&lines, item))
                .collect(),
            ..CompletionList::default()
        }))
    }

    /// The blocks that can surround the selection `range` of `uri`, where the editor asks for
    /// actions of the kinds `only` or of any; `None` where there are none.
    pub(super) fn surround(
        &self,
        uri: &Uri,
        range: Range,
        only: Option<&[CodeActionKind]>,
    ) -> Option<Vec<CodeActionResponse>> {
        let wanted = |only: &CodeActionKind| {
            let only = only.to_string();
            KIND.to_string()
                .strip_prefix(&only)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        if only.is_some_and(|only| !only.iter().any(wanted)) {
            return None;
        }
        let snippets = self.snippet_edits.load(Ordering::Relaxed);
        let actions = self.answer(uri, |component, text| {
            let lines = convert::lines(text);
            let start = lines.offset(range.start.line + 1, range.start.character)?;
            let end = lines.offset(range.end.line + 1, range.end.character)?;
            let blocks = snippets::surround(component, text, Span::new(start, end));
            let actions: Vec<_> = (blocks.into_iter())
                .map(|block| {
                    let edited = convert::range(&lines, block.span);
                    // A snippet edit only goes in a list of document changes.
                    let edit = if snippets {
                        let edit = SnippetTextEdit {
                            range: edited,
                            snippet: StringValue {
                                value: block.snippet,
                            },
                            annotation_id: None,
                        };
                        WorkspaceEdit {
                            document_changes: Some(vec![DocumentChange::TextDocumentEdit(
                                TextDocumentEdit {
                                    text_document: OptionalVersionedTextDocumentIdentifier {
                                        version: None,
                                        text_document_identifier: TextDocumentIdentifier {
                                            uri: uri.clone(),
                                        },
                                    },
                                    edits: vec![edit.into()],
                                },
                            )]),
                            ..WorkspaceEdit::default()
                        }
                    } else {
                        let edit = TextEdit::new(edited, block.plain);
                        WorkspaceEdit {
                            changes: Some(HashMap::from([(uri.clone(), vec![edit])])),
                            ..WorkspaceEdit::default()
                        }
                    };
                    CodeAction {
                        title: format!("Surround with {}", block.description),
                        kind: Some(KIND),
                        edit: Some(edit),
                        ..CodeAction::default()
                    }
                    .into()
                })
                .collect();
            (!actions.is_empty()).then_some(actions)
        });
        actions.flatten()
    }
}
