//! The lines the checker's code actions and completions add to a component's script, such as
//! imports.
//!
//! They keep the script's indentation: the checker reads the script without it, so the first
//! import it adds to a script starts at the line's start. In a component without a script, where
//! the checker's place for them is in the markup, they get a script of their own.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use oxc_language_server::uri_utils::file_path_to_uri;
use rsvelte_svelte_editor::indentation;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tower_lsp_server::gen_lsp_types::{
    CodeAction, CodeActionResponse, CompletionItem, DocumentChange, Edit, Position, Range,
    TextEdit, Uri, WorkspaceEdit,
};

use super::components;
use super::documents::Documents;
use crate::release::language_server::convert;
use crate::release::language_server::plugins::Current;
use crate::release::language_server::rpc::{Id, Message};

/// The checker's requests whose answers may add lines, until it answers them.
pub(super) struct AddedLines {
    documents: Arc<Documents>,
    plugins: Current,
    asked: Mutex<HashMap<Id, Asked>>,
}

#[derive(Clone, Copy)]
enum Asked {
    Actions,
    Action,
    Completion,
}

impl AddedLines {
    pub(super) fn new(documents: Arc<Documents>, plugins: Current) -> Self {
        Self {
            documents,
            plugins,
            asked: Mutex::default(),
        }
    }

    /// Keeps the id of the editor's `request` for code actions, or to resolve one or a completion.
    pub(super) fn ask(&self, request: &Message) {
        let asked = match request.method.as_deref() {
            Some("textDocument/codeAction") => Asked::Actions,
            Some("codeAction/resolve") => Asked::Action,
            Some("completionItem/resolve") => Asked::Completion,
            _ => return,
        };
        if let Some(id) = request.id.clone() {
            (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).insert(id, asked);
        }
    }

    /// The checker's `answer`, with the lines it adds as the component takes them.
    pub(super) fn answered(&self, mut answer: Message) -> Message {
        let asked = (answer.id.as_ref())
            .and_then(|id| (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).remove(id));
        let fitted = match asked {
            Some(Asked::Actions) => rewritten::<Vec<CodeActionResponse>>(&answer, |actions| {
                let mut changed = false;
                for action in actions {
                    if let CodeActionResponse::CodeAction(action) = action {
                        changed |= action.edit.as_mut().is_some_and(|edit| self.fit(edit));
                    }
                }
                changed
            }),
            Some(Asked::Action) => rewritten::<CodeAction>(&answer, |action| {
                action.edit.as_mut().is_some_and(|edit| self.fit(edit))
            }),
            Some(Asked::Completion) => rewritten::<CompletionItem>(&answer, |item| {
                let Some(uri) = completed_in(item) else {
                    return false;
                };
                (item.additional_text_edits.as_mut())
                    .is_some_and(|edits| self.fit_document(&uri, edits.iter_mut().collect()))
            }),
            None => None,
        };
        if let Some(result) = fitted {
            answer.result = Some(result);
        }
        answer
    }

    /// Fits the lines `edit` inserts in open components; whether it changed.
    fn fit(&self, edit: &mut WorkspaceEdit) -> bool {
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
        let mut changed = false;
        for (uri, edits) in by_document {
            changed |= self.fit_document(uri, edits);
        }
        changed
    }

    /// Fits the lines `edits` insert in the open component `uri`; whether they changed.
    fn fit_document(&self, uri: &Uri, edits: Vec<&mut TextEdit>) -> bool {
        if !components(uri.as_str()) {
            return false;
        }
        let Some(text) = self.documents.text(uri) else {
            return false;
        };
        let Ok(component) = rsvelte_svelte_syntax::parse::parse_for_editor(&text)
            .or_else(rsvelte_svelte_syntax::parse::ParseError::into_kept)
        else {
            return false;
        };
        let edits = (edits.into_iter()).filter(|edit| edit.range.start == edit.range.end);
        if component.scripts().next().is_none() {
            let start_tag = (self.plugins.borrow().svelte.default_script_language).start_tag();
            return in_new_script(edits, start_tag, &text);
        }
        let mut changed = false;
        let lines = convert::lines(&text);
        for edit in edits {
            let at = edit.range.start;
            let Some(offset) = lines.offset(at.line + 1, at.character) else {
                continue;
            };
            if let Some(script) = indentation::of_script(&component, &text, offset) {
                let added = indentation::indented(&edit.new_text, at.character == 0, script);
                if added != edit.new_text {
                    edit.new_text = added;
                    changed = true;
                }
            }
        }
        changed
    }
}

/// Moves the imports that `edits` insert to a new script at the start of `text`, a component
/// without one; whether there are any.
fn in_new_script<'e>(
    edits: impl Iterator<Item = &'e mut TextEdit>,
    start_tag: &str,
    text: &str,
) -> bool {
    let mut imports: Vec<&mut TextEdit> = edits
        .filter(|edit| edit.new_text.trim_start().starts_with("import "))
        .collect();
    let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let indentation = indentation::of_lines(text);
    let mut script = format!("{start_tag}{line_end}");
    for line in imports.iter().flat_map(|edit| edit.new_text.lines()) {
        if !line.trim().is_empty() {
            script.extend([indentation, line, line_end]);
        }
    }
    script.extend(["</script>", line_end, line_end]);
    let Some((first, rest)) = imports.split_first_mut() else {
        return false;
    };
    let start = Position::new(0, 0);
    first.range = Range::new(start, start);
    first.new_text = script;
    for edit in rest {
        edit.range = Range::new(start, start);
        edit.new_text.clear();
    }
    true
}

/// The document of the checker's completion `item`.
fn completed_in(item: &CompletionItem) -> Option<Uri> {
    let path = item.data.as_ref()?.get("fileName")?.as_str()?;
    file_path_to_uri(path)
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
