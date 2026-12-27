//! What the checker answers in TypeScript and JavaScript files. The editor's own TypeScript, which
//! reads no component, may answer there too. Beside it, the checker adds only what lies in a
//! component, so the editor shows nothing twice.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::sync::mpsc;

use super::asks::Asks;
use super::projected::{Projected, written_items};
use super::{Object, components};
use crate::release::language_server::router::document_of;
use crate::release::language_server::rpc::{Id, Message};

/// The extensions of the files TypeScript reads without a content mapper.
const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// Whether the document at `uri` is a TypeScript or JavaScript file.
pub(in crate::release::language_server) fn scripts(uri: &str) -> bool {
    (uri.rsplit_once('.')).is_some_and(|(_, extension)| EXTENSIONS.contains(&extension))
}

/// How much the checker answers in scripts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Wanted {
    Nothing,
    /// What lies in a component.
    Components,
    Everything,
}

impl Wanted {
    /// What an editor that starts the server with the `initialize` parameters wants. `everything`:
    /// the command line asks for it.
    pub(super) fn read(everything: bool, initialize: Option<&RawValue>) -> Self {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Parameters {
            initialization_options: Options,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Options {
            typescript_files: String,
        }
        if everything {
            return Self::Everything;
        }
        let given =
            initialize.and_then(|given| serde_json::from_str::<Parameters>(given.get()).ok());
        match given {
            Some(given) if given.initialization_options.typescript_files == "components" => {
                Self::Components
            }
            _ => Self::Nothing,
        }
    }
}

/// What stays of the checker's answer to a request in a script.
#[derive(Clone, Copy)]
enum Kept {
    /// The places in components.
    Places,
    /// The whole edit, where it changes a component.
    Edit,
    /// The names that components export.
    Completions,
    /// The symbols in components.
    Symbols,
}

/// The requests in scripts, until the checker answers them.
pub(super) struct Scripts {
    wanted: Wanted,
    asks: Arc<Asks>,
    asked: Mutex<HashMap<Id, Kept>>,
}

impl Scripts {
    pub(super) fn new(wanted: Wanted, asks: Arc<Asks>) -> Self {
        Self {
            wanted,
            asks,
            asked: Mutex::default(),
        }
    }

    /// The editor's `request`, unless it is one in a script that this server answers itself.
    pub(super) fn ask(
        &self,
        mut request: Message,
        checker: &mpsc::UnboundedSender<Message>,
        router: &mpsc::UnboundedSender<Message>,
    ) -> Option<Message> {
        let of_workspace = request.method.as_deref() == Some("workspace/symbol");
        if self.wanted == Wanted::Everything
            || request.id.is_none()
            || !(of_workspace || document_of(&request).is_some_and(|uri| scripts(&uri)))
        {
            return Some(request);
        }
        let id = request.id.take()?;
        let kept = match request.method.as_deref() {
            _ if of_workspace => Some(Kept::Symbols),
            _ if self.wanted == Wanted::Nothing => None,
            Some("textDocument/hover") => {
                self.hover(id, request.parameters, checker, router);
                return None;
            }
            Some(
                "textDocument/definition"
                | "textDocument/typeDefinition"
                | "textDocument/implementation"
                | "textDocument/references",
            ) => Some(Kept::Places),
            Some("textDocument/rename") => Some(Kept::Edit),
            Some("textDocument/completion") => Some(Kept::Completions),
            Some("textDocument/prepareRename") => {
                request.id = Some(id);
                return Some(request);
            }
            _ => None,
        };
        let Some(kept) = kept else {
            drop(router.send(Message::empty(id)));
            return None;
        };
        (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).insert(id.clone(), kept);
        request.id = Some(id);
        Some(request)
    }

    /// Answers the editor's hover `id` where the name it points at is declared in a component.
    fn hover(
        &self,
        id: Id,
        parameters: Option<Box<RawValue>>,
        checker: &mpsc::UnboundedSender<Message>,
        router: &mpsc::UnboundedSender<Message>,
    ) {
        let definition = (self.asks).ask("textDocument/definition", parameters.clone(), checker);
        let hover = self.asks.ask("textDocument/hover", parameters, checker);
        let router = router.clone();
        tokio::spawn(async move {
            let declared = definition.await.ok().and_then(|answer| answer.result);
            let in_component = (declared.as_deref().and_then(places))
                .is_some_and(|places| places.iter().any(|place| is_in_component(place)));
            let hover = (hover.await.ok().filter(|_| in_component))
                .and_then(|answer| Projected::renamed(answer).result);
            drop(router.send(match hover {
                Some(hover) => Message::answer(id, Some(hover)),
                None => Message::empty(id),
            }));
        });
    }

    /// The checker's `answer`, with what the editor's own TypeScript does not give.
    pub(super) fn answered(&self, mut answer: Message) -> Message {
        let kept = (answer.id.as_ref())
            .and_then(|id| (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).remove(id));
        let Some(kept) = kept else {
            return answer;
        };
        answer.result = answer.result.and_then(|result| match kept {
            Kept::Places => {
                let mut places = places(&result)?;
                places.retain(|place| is_in_component(place));
                serde_json::value::to_raw_value(&places).ok()
            }
            Kept::Edit => changes_a_component(&result).then_some(result),
            Kept::Completions => written_items(&result, is_of_a_component),
            Kept::Symbols => written_items(&result, |symbol| {
                #[derive(Deserialize)]
                struct Symbol<'a> {
                    #[serde(borrow)]
                    location: &'a RawValue,
                }
                serde_json::from_str::<Symbol<'_>>(symbol.get())
                    .is_ok_and(|symbol| is_in_component(symbol.location))
            }),
        });
        if answer.result.is_none()
            && answer.error.is_none()
            && let Some(id) = answer.id.take()
        {
            return Message::empty(id);
        }
        answer
    }
}

/// The places of `result`, one or a list of them.
fn places(result: &RawValue) -> Option<Vec<&RawValue>> {
    serde_json::from_str(result.get()).unwrap_or_else(|_| Some(vec![result]))
}

/// Whether a location, or a link to one, is in a component.
pub(super) fn is_in_component(place: &RawValue) -> bool {
    #[derive(Deserialize)]
    struct Place {
        #[serde(alias = "targetUri")]
        uri: String,
    }
    serde_json::from_str::<Place>(place.get()).is_ok_and(|place| components(&place.uri))
}

/// Whether the workspace edit `edit` changes a component.
fn changes_a_component(edit: &RawValue) -> bool {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    struct Edit {
        changes: Object,
        document_changes: Vec<Change>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Change {
        text_document: Option<Document>,
    }
    #[derive(Deserialize)]
    struct Document {
        uri: String,
    }
    let Ok(edit) = serde_json::from_str::<Option<Edit>>(edit.get()) else {
        return false;
    };
    let edit = edit.unwrap_or_default();
    let changed = (edit.document_changes.iter()).filter_map(|change| change.text_document.as_ref());
    (edit.changes.keys())
        .chain(changed.map(|document| &document.uri))
        .any(|uri| components(uri))
}

/// Whether completing `item` imports from a component.
fn is_of_a_component(item: &RawValue) -> bool {
    #[derive(Deserialize)]
    struct Item {
        data: Data,
    }
    #[derive(Deserialize)]
    struct Data {
        source: String,
    }
    serde_json::from_str::<Item>(item.get()).is_ok_and(|item| components(&item.data.source))
}
