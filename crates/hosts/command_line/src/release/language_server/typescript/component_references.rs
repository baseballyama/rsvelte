//! The places that use a component, which the official server answers under its own method,
//! outside the protocol, as TypeScript's references of the component's default export. That
//! export maps to no place in the component, so the server asks the checker for the references of
//! each default import of the component instead, in the file that writes it. The references of a
//! name that is a component, such as its tag, are those places too.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use oxc_language_server::uri_utils::uri_to_file_path;
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::sync::{mpsc, oneshot};
use tower_lsp_server::gen_lsp_types::{
    Location, PartialResultParams, Position, Range, ReferenceContext, ReferenceParams,
    TextDocumentIdentifier, TextDocumentPositionParams, Uri, WorkDoneProgressParams,
};

use super::asks::Asks;
use super::components;
use super::documents::Documents;
use crate::release::language_server::convert;
use crate::release::language_server::rpc::{Id, Message, OneUri};
use crate::release::language_server::workspace::{
    imports_modules, module_names, references_of, sources,
};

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
            let places = references.uses(target, Vec::new(), &checker).await;
            let result = serde_json::value::to_raw_value(&places).ok();
            drop(router.send(Message::answer(id, result)));
        });
    }

    /// The checker's answer to the editor's references request `parameters`; where the name at
    /// its position is a component, with the places in other files that use it.
    pub(super) fn at(
        self: Arc<Self>,
        parameters: Option<&RawValue>,
        checker: mpsc::UnboundedSender<Message>,
    ) -> impl Future<Output = Option<Message>> + Send + use<> {
        // Asked here, before the editor's next change reaches the checker.
        let definition = (self.asks).ask(
            "textDocument/definition",
            parameters.map(ToOwned::to_owned),
            &checker,
        );
        let references = (self.asks).ask(
            "textDocument/references",
            parameters.map(ToOwned::to_owned),
            &checker,
        );
        let names_a_module = parameters.is_some_and(|at| self.names_a_module(at));
        async move {
            let mut answer = references.await.ok()?;
            let component = definition.await.ok().and_then(|answer| component(&answer));
            if let Some(target) = component.filter(|_| answer.error.is_none() && !names_a_module) {
                let places = self.uses(target, locations(&answer), &checker).await;
                answer.result = serde_json::value::to_raw_value(&places).ok();
            }
            Some(answer)
        }
    }

    /// Whether the position the request's `parameters` give is in the module name of an import,
    /// whose references are the module's, not the component's.
    fn names_a_module(&self, parameters: &RawValue) -> bool {
        let Ok(at) = serde_json::from_str::<TextDocumentPositionParams>(parameters.get()) else {
            return false;
        };
        let uri = &at.text_document.uri;
        let (Some(path), Some(text)) = (uri_to_file_path(uri), self.documents.text(uri)) else {
            return false;
        };
        let offset = convert::lines(&text).offset(at.position.line + 1, at.position.character);
        offset.is_some_and(|offset| {
            (module_names(&path, &text).iter())
                .any(|name| name.span.start_offset <= offset && offset <= name.span.end_offset)
        })
    }

    /// `found` and the places that use the component at `target`, without end tags, each once.
    async fn uses(
        self: Arc<Self>,
        target: PathBuf,
        found: Vec<Location>,
        checker: &mpsc::UnboundedSender<Message>,
    ) -> Vec<Location> {
        let finding = Arc::clone(&self);
        let imports = tokio::task::spawn_blocking(move || finding.imports(&target)).await;
        let imports = imports.unwrap_or_default();
        let answers: Vec<_> = (imports.iter())
            .map(|import| self.ask(import, checker))
            .collect();
        let mut places = found;
        for answer in answers {
            if let Ok(answer) = answer.await {
                places.extend(locations(&answer));
            }
        }
        let mut texts = self.documents.all();
        texts.extend((imports.into_iter()).map(|import| (import.uri, import.text)));
        let mut seen = HashSet::new();
        places.retain(|place| {
            let text = texts.get(&place.uri).map_or("", |text| &**text);
            place.range.start != place.range.end
                && !is_end_tag(text, place.range.start)
                && seen.insert((place.uri.clone(), place.range.start, place.range.end))
        });
        places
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

/// The component whose default export the checker's `answer` to a definition request names. The
/// export has no place of its own in the component, so the answer is the empty range at its start.
fn component(answer: &Message) -> Option<PathBuf> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Definitions {
        List(Vec<Definition>),
        One(Definition),
    }
    #[derive(Deserialize)]
    struct Definition {
        #[serde(alias = "targetUri")]
        uri: Uri,
        #[serde(alias = "targetSelectionRange")]
        range: Range,
    }
    let definitions = serde_json::from_str(answer.result.as_deref()?.get()).ok()?;
    let definition = match definitions {
        Definitions::List(list) => list.into_iter().next()?,
        Definitions::One(definition) => definition,
    };
    (components(definition.uri.as_str()) && definition.range == Range::default())
        .then(|| uri_to_file_path(&definition.uri).map(std::borrow::Cow::into_owned))?
}

/// Whether the name at `start` in `text` is an end tag's, which the official server leaves out.
fn is_end_tag(text: &str, start: Position) -> bool {
    let offset = convert::lines(text).offset(start.line + 1, start.character);
    offset.is_some_and(|offset| text[..offset as usize].ends_with('/'))
}
