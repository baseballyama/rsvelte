//! The editor's text of each document it has open, which the server reads beside the checker.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::value::RawValue;
use tower_lsp_server::gen_lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    TextDocumentContentChangeEvent, Uri,
};

use crate::release::language_server::rpc::Message;

#[derive(Default)]
pub(super) struct Documents {
    open: Mutex<HashMap<Uri, Arc<str>>>,
}

impl Documents {
    /// Keeps the text of the document `notification` opens, changes or closes; the editor sends
    /// each change whole.
    pub(super) fn read(&self, notification: &Message) {
        let parameters = notification.parameters.as_deref().map_or("", RawValue::get);
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        match notification.method.as_deref() {
            Some("textDocument/didOpen") => {
                if let Ok(opened) = serde_json::from_str::<DidOpenTextDocumentParams>(parameters) {
                    let document = opened.text_document;
                    open.insert(document.uri, document.text.into());
                }
            }
            Some("textDocument/didChange") => {
                let Ok(changed) = serde_json::from_str::<DidChangeTextDocumentParams>(parameters)
                else {
                    return;
                };
                if let Some(
                    TextDocumentContentChangeEvent::TextDocumentContentChangeWholeDocument(change),
                ) = changed.content_changes.into_iter().last()
                {
                    let uri = changed.text_document.text_document_identifier.uri;
                    open.insert(uri, change.text.into());
                }
            }
            Some("textDocument/didClose") => {
                if let Ok(closed) = serde_json::from_str::<DidCloseTextDocumentParams>(parameters) {
                    open.remove(&closed.text_document.uri);
                }
            }
            _ => {}
        }
    }

    /// The text of the open document `uri`.
    pub(super) fn text(&self, uri: &Uri) -> Option<Arc<str>> {
        (self.open.lock().unwrap_or_else(PoisonError::into_inner))
            .get(uri)
            .cloned()
    }

    /// The text of each open document.
    pub(super) fn all(&self) -> HashMap<Uri, Arc<str>> {
        (self.open.lock().unwrap_or_else(PoisonError::into_inner)).clone()
    }
}
