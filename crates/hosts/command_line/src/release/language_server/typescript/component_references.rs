//! The places that use a component, which the official server answers under its own method,
//! outside the protocol, as TypeScript's references of the component's default export. That
//! export maps to no place in the component, so the server asks the checker for the references of
//! each default import of the component instead, in the file that writes it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use oxc_language_server::uri_utils::uri_to_file_path;
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::sync::{mpsc, oneshot};
use tower_lsp_server::gen_lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams, Location,
    PartialResultParams, Position, ReferenceContext, ReferenceParams,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentPositionParams, Uri,
    WorkDoneProgressParams,
};

use crate::release::language_server::convert;
use crate::release::language_server::rpc::{Id, Message};
use crate::release::language_server::workspace::{imports_modules, references_of, sources};

/// The method the Svelte extension for VS Code asks to find the references of a component.
pub(super) const METHOD: &str = "$/getComponentReferences";

/// What the server keeps to answer [`METHOD`].
pub(super) struct References {
    folders: Vec<PathBuf>,
    /// The editor's text of each open document.
    open: Mutex<HashMap<Uri, Arc<str>>>,
    /// Where the answer to each request this server asks the checker goes, by its id.
    waiting: Mutex<HashMap<Id, oneshot::Sender<Message>>>,
    asked: AtomicU64,
}

/// A default import of the component: the file that writes it, with its text, and where its
/// name is.
struct Import {
    uri: Uri,
    text: Arc<str>,
    name: Position,
}

impl References {
    pub(super) fn new(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            open: Mutex::default(),
            waiting: Mutex::default(),
            asked: AtomicU64::new(0),
        }
    }

    /// Keeps the editor's text of the document `notification` opens, changes or closes; the
    /// editor sends each change whole.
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
                    open.insert(
                        changed.text_document.text_document_identifier.uri,
                        change.text.into(),
                    );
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

    /// The checker's `answer`, unless it answers a request of this server, which takes it.
    pub(super) fn answered(&self, answer: Message) -> Option<Message> {
        let waiting = (answer.id.as_ref()).and_then(|id| {
            (self.waiting.lock().unwrap_or_else(PoisonError::into_inner)).remove(id)
        });
        match waiting {
            Some(waiting) => {
                drop(waiting.send(answer));
                None
            }
            None => Some(answer),
        }
    }

    /// Answers the editor's request `id` for the places that use the component its `parameters`
    /// name, once the checker has found them.
    pub(super) fn find(
        self: &Arc<Self>,
        id: Id,
        parameters: Option<&RawValue>,
        checker: &mpsc::UnboundedSender<Message>,
        router: &mpsc::UnboundedSender<Message>,
    ) {
        let component = parameters.and_then(|uri| serde_json::from_str::<Uri>(uri.get()).ok());
        let Some(target) = component.and_then(|uri| Some(uri_to_file_path(&uri)?.into_owned()))
        else {
            drop(router.send(Message::empty(id)));
            return;
        };
        let (references, checker, router) = (Arc::clone(self), checker.clone(), router.clone());
        tokio::spawn(async move {
            let finding = Arc::clone(&references);
            let imports = tokio::task::spawn_blocking(move || finding.imports(&target)).await;
            let mut answers = Vec::new();
            for import in imports.iter().flatten() {
                answers.push(references.ask(import, &checker));
            }
            let mut places = Vec::new();
            for answer in answers {
                if let Ok(answer) = answer.await {
                    places.extend(locations(&answer));
                }
            }
            let texts: HashMap<&Uri, &str> = (imports.iter().flatten())
                .map(|import| (&import.uri, &*import.text))
                .collect();
            let mut seen = HashSet::new();
            places.retain(|place| {
                let text = texts.get(&place.uri).copied().unwrap_or_default();
                place.range.start != place.range.end
                    && !is_end_tag(text, place.range.start)
                    && seen.insert((place.uri.clone(), place.range.start, place.range.end))
            });
            let result = serde_json::value::to_raw_value(&places).ok();
            drop(router.send(Message::answer(id, result)));
        });
    }

    /// Each default import of the component at `target` below the workspace folders.
    fn imports(&self, target: &std::path::Path) -> Vec<Import> {
        let open = (self.open.lock().unwrap_or_else(PoisonError::into_inner)).clone();
        let sources = sources(
            &self.folders,
            &|uri| open.get(uri).cloned(),
            &imports_modules,
        );
        (references_of(target, &sources).into_iter())
            .filter_map(|(source, name)| {
                let range = convert::range(&convert::lines(&source.text), name.default?);
                Some(Import {
                    uri: source.uri.clone(),
                    text: Arc::clone(&source.text),
                    name: range.start,
                })
            })
            .collect()
    }

    /// Asks the checker for the references of `import`'s name, its declaration too.
    fn ask(
        &self,
        import: &Import,
        checker: &mpsc::UnboundedSender<Message>,
    ) -> oneshot::Receiver<Message> {
        let id = Id::String(format!(
            "rsvelte/references/{}",
            self.asked.fetch_add(1, Ordering::Relaxed)
        ));
        let (answer, answered) = oneshot::channel();
        (self.waiting.lock().unwrap_or_else(PoisonError::into_inner)).insert(id.clone(), answer);
        let parameters = ReferenceParams {
            text_document_position_params: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier::new(import.uri.clone()),
                position: import.name,
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
            context: ReferenceContext {
                include_declaration: true,
            },
        };
        let mut request = Message::notification(
            "textDocument/references",
            serde_json::value::to_raw_value(&parameters).ok(),
        );
        request.id = Some(id);
        drop(checker.send(request));
        answered
    }
}

/// The locations of the checker's `answer` to a references request.
fn locations(answer: &Message) -> Vec<Location> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Places(Option<Vec<Location>>);
    (answer.result.as_deref())
        .and_then(|result| serde_json::from_str::<Places>(result.get()).ok())
        .and_then(|places| places.0)
        .unwrap_or_default()
}

/// Whether the name at `start` in `text` is an end tag's, which the official server leaves out.
fn is_end_tag(text: &str, start: Position) -> bool {
    let offset = convert::lines(text).offset(start.line + 1, start.character);
    offset.is_some_and(|offset| text[..offset as usize].ends_with('/'))
}
