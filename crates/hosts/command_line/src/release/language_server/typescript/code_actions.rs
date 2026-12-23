//! The checker's code actions, whose lines added to a component's script keep the script's
//! indentation. The checker reads the script without it, so the first import it adds to a script
//! starts at the line's start.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use rsvelte_svelte_editor::indentation;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tower_lsp_server::gen_lsp_types::{
    CodeAction, CodeActionResponse, DocumentChange, Edit, TextEdit, Uri, WorkspaceEdit,
};

use super::components;
use super::documents::Documents;
use crate::release::language_server::convert;
use crate::release::language_server::rpc::{Id, Message};

/// The checker's code action requests, until it answers them.
pub(super) struct CodeActions {
    documents: Arc<Documents>,
    /// Whether each request resolves one action, by its id.
    asked: Mutex<HashMap<Id, bool>>,
}

impl CodeActions {
    pub(super) fn new(documents: Arc<Documents>) -> Self {
        Self {
            documents,
            asked: Mutex::default(),
        }
    }

    /// Keeps the id of the editor's `request` for code actions, or to resolve one.
    pub(super) fn ask(&self, request: &Message) {
        let resolves = match request.method.as_deref() {
            Some("textDocument/codeAction") => false,
            Some("codeAction/resolve") => true,
            _ => return,
        };
        if let Some(id) = request.id.clone() {
            (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).insert(id, resolves);
        }
    }

    /// The checker's `answer`, with the lines its actions add to a script indented as the script.
    pub(super) fn answered(&self, mut answer: Message) -> Message {
        let resolves = (answer.id.as_ref())
            .and_then(|id| (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).remove(id));
        let indented = match resolves {
            Some(false) => rewritten::<Vec<CodeActionResponse>>(&answer, |actions| {
                let mut changed = false;
                for action in actions {
                    if let CodeActionResponse::CodeAction(action) = action {
                        changed |= action.edit.as_mut().is_some_and(|edit| self.indent(edit));
                    }
                }
                changed
            }),
            Some(true) => rewritten::<CodeAction>(&answer, |action| {
                action.edit.as_mut().is_some_and(|edit| self.indent(edit))
            }),
            None => None,
        };
        if let Some(result) = indented {
            answer.result = Some(result);
        }
        answer
    }

    /// Indents the lines `edit` inserts in the scripts of open components; whether it changed.
    fn indent(&self, edit: &mut WorkspaceEdit) -> bool {
        let mut by_document: Vec<(&Uri, Vec<&mut TextEdit>)> = Vec::new();
        for (uri, edits) in edit.changes.iter_mut().flatten() {
            by_document.push((uri, edits.iter_mut().collect()));
        }
        for change in edit.document_changes.iter_mut().flatten() {
            let DocumentChange::TextDocumentEdit(document) = change else {
                continue;
            };
            let edits = (document.edits.iter_mut()).filter_map(|edit| match edit {
                Edit::TextEdit(edit) => Some(edit),
                Edit::AnnotatedTextEdit(annotated) => Some(&mut annotated.text_edit),
                Edit::SnippetTextEdit(_) => None,
            });
            by_document.push((
                &document.text_document.text_document_identifier.uri,
                edits.collect(),
            ));
        }
        let mut changed = HashSet::new();
        for (uri, edits) in by_document {
            if !components(uri.as_str()) {
                continue;
            }
            let Some(text) = self.documents.text(uri) else {
                continue;
            };
            let Ok(component) = rsvelte_svelte_syntax::parse::parse_for_editor(&text)
                .or_else(rsvelte_svelte_syntax::parse::ParseError::into_kept)
            else {
                continue;
            };
            let lines = convert::lines(&text);
            for edit in edits
                .into_iter()
                .filter(|edit| edit.range.start == edit.range.end)
            {
                let at = edit.range.start;
                let Some(offset) = lines.offset(at.line + 1, at.character) else {
                    continue;
                };
                if let Some(script) = indentation::of_script(&component, &text, offset) {
                    let added = indentation::indented(&edit.new_text, at.character == 0, script);
                    if added != edit.new_text {
                        edit.new_text = added;
                        changed.insert(uri.clone());
                    }
                }
            }
        }
        !changed.is_empty()
    }
}

/// The result of `answer` that `change` changes, where it does.
fn rewritten<T: DeserializeOwned + Serialize>(
    answer: &Message,
    change: impl FnOnce(&mut T) -> bool,
) -> Option<Box<serde_json::value::RawValue>> {
    let mut result: T = serde_json::from_str(answer.result.as_deref()?.get()).ok()?;
    change(&mut result).then_some(())?;
    serde_json::value::to_raw_value(&result).ok()
}
