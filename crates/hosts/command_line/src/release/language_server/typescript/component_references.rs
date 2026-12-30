//! The places that use a component, which the official server answers under its own method,
//! outside the protocol, as TypeScript's references of the component's default export. That
//! export maps to no place in the component, so the server asks the checker for the references of
//! each default import of the component instead, in the file that writes it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use oxc_language_server::uri_utils::uri_to_file_path;
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::sync::{mpsc, oneshot};
use tower_lsp_server::gen_lsp_types::{
    Location, PartialResultParams, Position, ReferenceContext, ReferenceParams,
    TextDocumentIdentifier, TextDocumentPositionParams, Uri, WorkDoneProgressParams,
};

use super::asks::Asks;
use super::documents::Documents;
use crate::release::language_server::convert;
use crate::release::language_server::rpc::{Id, Message, OneUri};
use crate::release::language_server::workspace::{imports_modules, references_of, sources};

/// The method the Svelte extension for VS Code asks to find the references of a component.
pub(super) const METHOD: &str = "$/getComponentReferences";

/// What the server keeps to answer [`METHOD`].
pub(super) struct References {
    folders: Vec<PathBuf>,
    documents: Arc<Documents>,
    asks: Arc<Asks>,
}

/// A default import of the component: the file that writes it, with its text, and where its
/// name is.
struct Import {
    uri: Uri,
    text: Arc<str>,
    name: Position,
}

impl References {
    pub(super) const fn new(
        folders: Vec<PathBuf>,
        documents: Arc<Documents>,
        asks: Arc<Asks>,
    ) -> Self {
        Self {
            folders,
            documents,
            asks,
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
        let given = parameters.map_or("null", RawValue::get);
        let component = match serde_json::from_str::<OneUri>(given) {
            Ok(component) => component.into_uri(),
            Err(error) => {
                // The protocol's InvalidParams.
                drop(router.send(Message::error(id, -32602, &error.to_string())));
                return;
            }
        };
        let Some(target) = uri_to_file_path(&component).map(std::borrow::Cow::into_owned) else {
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
        let open = self.documents.all();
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
        self.asks.ask(
            "textDocument/references",
            serde_json::value::to_raw_value(&parameters).ok(),
            checker,
        )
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
