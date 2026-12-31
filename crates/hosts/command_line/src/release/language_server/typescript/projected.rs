//! The checker's answers without what only the projections have: the helpers they call, and the
//! suffix that keeps a component's default export apart from the component's own names.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use oxc_language_server::uri_utils::uri_to_file_path;
use serde::Deserialize;
use serde_json::value::RawValue;
use tower_lsp_server::gen_lsp_types::{CompletionParams, SymbolKind, Uri};

use super::documents::Documents;
use super::scripts::is_in_component;
use super::{Object, components, raw};
use crate::release::language_server::convert;
use crate::release::language_server::router::document_of;
use crate::release::language_server::rpc::{Id, Message};

/// The suffix of the name of a component's default export.
const SUFFIX: &str = "__SvelteComponent_";

/// How the module name of a component ends in the checker's JSON.
const COMPONENT_SOURCE: &str = ".svelte\"";

/// The files whose parameters name no argument that a person writes.
const HELPERS: &[&str] = &[
    "/rsvelte/content-mapper/environment.d.ts",
    "/svelte-html.d.ts",
];

/// svelte2tsx's global types, which the official server hides.
const TYPES: &[&str] = &[
    "Svelte2TsxComponent",
    "Svelte2TsxComponentConstructorParameters",
    "SvelteComponentConstructor",
    "SvelteActionReturnType",
    "SvelteTransitionConfig",
    "SvelteTransitionReturnType",
    "SvelteAnimationReturnType",
    "SvelteWithOptionalProps",
    "SvelteAllProps",
    "SveltePropsAnyFallback",
    "SvelteSlotsAnyFallback",
    "SvelteRestProps",
    "SvelteSlots",
    "SvelteStore",
];

/// The checker's requests whose answers list what a projection may add to, until it answers.
#[derive(Default)]
pub(super) struct Projected {
    documents: Arc<Documents>,
    asked: Mutex<HashMap<Id, Listed>>,
}

enum Listed {
    /// With what a request in a component asks.
    Completions(Option<CompletionParams>),
    Hints,
    Calls,
    Outline,
    WorkspaceSymbols,
}

impl Projected {
    pub(super) fn new(documents: Arc<Documents>) -> Self {
        Self {
            documents,
            asked: Mutex::default(),
        }
    }

    /// Keeps the id of the editor's `request` for a list.
    pub(super) fn ask(&self, request: &Message) {
        let listed = match request.method.as_deref() {
            Some("textDocument/completion") => Listed::Completions(
                (request.parameters.as_deref())
                    .filter(|_| document_of(request).is_some_and(|uri| components(&uri)))
                    .and_then(|given| serde_json::from_str(given.get()).ok()),
            ),
            Some("textDocument/inlayHint") => Listed::Hints,
            Some("callHierarchy/incomingCalls" | "callHierarchy/outgoingCalls") => Listed::Calls,
            Some("textDocument/documentSymbol")
                if document_of(request).is_some_and(|uri| components(&uri)) =>
            {
                Listed::Outline
            }
            Some("workspace/symbol") => Listed::WorkspaceSymbols,
            _ => return,
        };
        if let Some(id) = request.id.clone() {
            (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).insert(id, listed);
        }
    }

    /// The checker's `answer`, as the editor's documents name things.
    pub(super) fn answered(&self, mut answer: Message) -> Message {
        let listed = (answer.id.as_ref())
            .and_then(|id| (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).remove(id));
        let kept = match (listed, answer.result.as_deref()) {
            (Some(Listed::Completions(asked)), Some(result)) => {
                let names = names_in_scope(result);
                let kept = written_items(result, |item| is_written_completion(item, &names));
                match asked.filter(|asked| self.names_a_prop(asked, result)) {
                    Some(_) => kept.map(|kept| without_quotes(&kept).unwrap_or(kept)),
                    None => kept,
                }
            }
            (Some(Listed::Hints), Some(result)) => written(result, is_written_hint),
            (Some(Listed::Calls), Some(result)) => named_calls(result),
            (Some(Listed::Outline), Some(result)) => written_symbols(result, true),
            (Some(Listed::WorkspaceSymbols), Some(result)) => written_symbols(result, false),
            _ => None,
        };
        if kept.is_some() {
            answer.result = kept;
        }
        Self::renamed(answer)
    }

    /// Whether `result` has a name in quotes, as an object has it, where `asked` is about the
    /// name of a prop, which takes none.
    fn names_a_prop(&self, asked: &CompletionParams, result: &RawValue) -> bool {
        let at = &asked.text_document_position_params;
        ([r#""label":"\""#, r#""label":"'"#].iter()).any(|quoted| result.get().contains(quoted))
            && (self.documents.text(&at.text_document.uri)).is_some_and(|text| {
                let offset =
                    (convert::lines(&text)).offset(at.position.line + 1, at.position.character);
                let component = rsvelte_svelte_syntax::parse::parse_for_editor(&text)
                    .or_else(rsvelte_svelte_syntax::parse::ParseError::into_kept);
                offset
                    .zip(component.ok())
                    .is_some_and(|(offset, component)| {
                        rsvelte_svelte_editor::tags::between_attributes(&component, &text, offset)
                    })
            })
    }

    /// The checker's `answer` with each component under its own name.
    pub(super) fn renamed(mut answer: Message) -> Message {
        if let Some(result) = (answer.result.as_deref()).and_then(without_suffix) {
            answer.result = Some(result);
        }
        answer
    }
}

/// The completions of `result`, a list or an object with one, that are `kept`.
pub(super) fn written_items(
    result: &RawValue,
    kept: impl Fn(&RawValue) -> bool,
) -> Option<Box<RawValue>> {
    let Ok(mut list) = serde_json::from_str::<Object>(result.get()) else {
        return written(result, kept);
    };
    let items = written(list.get("items")?, kept)?;
    list.insert("items".to_owned(), items);
    raw(&list)
}

/// The completions of `result` with no quotes around what each one names.
fn without_quotes(result: &RawValue) -> Option<Box<RawValue>> {
    let unquoted = |list: &RawValue| {
        let mut items: Vec<Object> = serde_json::from_str(list.get()).ok()?;
        for item in &mut items {
            for member in ["label", "insertText", "filterText"] {
                let Some(value) = item.get_mut(member) else {
                    continue;
                };
                let Ok(text) = serde_json::from_str::<String>(value.get()) else {
                    continue;
                };
                // An optional prop's label has a `?` after the quotes, which are the file's.
                let unquoted = ['"', '\''].into_iter().find_map(|quote| {
                    let (name, rest) = text.strip_prefix(quote)?.split_once(quote)?;
                    Some(format!("{name}{rest}"))
                });
                if let Some(unquoted) = unquoted {
                    *value = serde_json::value::to_raw_value(&unquoted).ok()?;
                }
            }
        }
        serde_json::value::to_raw_value(&items).ok()
    };
    let Ok(mut list) = serde_json::from_str::<Object>(result.get()) else {
        return unquoted(result);
    };
    let items = unquoted(list.get("items")?)?;
    list.insert("items".to_owned(), items);
    raw(&list)
}

/// The array `list` with the items that are `kept`.
fn written(list: &RawValue, kept: impl Fn(&RawValue) -> bool) -> Option<Box<RawValue>> {
    let mut items: Vec<&RawValue> = serde_json::from_str(list.get()).ok()?;
    items.retain(|item| kept(item));
    serde_json::value::to_raw_value(&items).ok()
}

/// A completion as far as this server reads it.
#[derive(Deserialize)]
struct Item<'a> {
    #[serde(borrow)]
    label: Cow<'a, str>,
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    /// The module that an import of the name would read.
    source: Option<String>,
}

impl Item<'_> {
    fn source(&self) -> Option<&str> {
        self.data.as_ref()?.source.as_deref()
    }
}

/// The names of the completions in `result` that need no import, where it also imports a component.
fn names_in_scope(result: &RawValue) -> HashSet<String> {
    #[derive(Deserialize)]
    struct List<'a> {
        #[serde(borrow)]
        items: Vec<Item<'a>>,
    }
    if !result.get().contains(COMPONENT_SOURCE) {
        return HashSet::new();
    }
    let items = serde_json::from_str::<List<'_>>(result.get()).map(|list| list.items);
    (items.unwrap_or_default().into_iter())
        .filter(|item| item.source().is_none())
        .map(|item| item.label.into_owned())
        .collect()
}

/// Whether a completion is not a name that only projections and their helpers declare, nor the
/// import of a component whose name is one of `in_scope` already. The checker offers that one, as
/// the default export has a name of its own.
fn is_written_completion(item: &RawValue, in_scope: &HashSet<String>) -> bool {
    let Ok(item) = serde_json::from_str::<Item<'_>>(item.get()) else {
        return true;
    };
    if let Some(source) = item.source() {
        return !(components(source) && in_scope.contains(item.label.trim_end_matches(SUFFIX)));
    }
    let label = &*item.label;
    let helper = ["__sveltets_", "__rsvelte_", "$$_"]
        .iter()
        .any(|prefix| label.starts_with(prefix));
    // An import has the name the editor's document gives it, so this is the document's own export.
    let export = label.ends_with(SUFFIX);
    !(helper || export || matches!(label, "$$render" | "svelteHTML") || TYPES.contains(&label))
}

/// Whether a hint does not name the parameter of a helper.
fn is_written_hint(hint: &RawValue) -> bool {
    #[derive(Deserialize)]
    struct Hint {
        label: Label,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Label {
        Parts(Vec<Part>),
        Text(serde::de::IgnoredAny),
    }
    #[derive(Deserialize)]
    struct Part {
        location: Option<Location>,
    }
    #[derive(Deserialize)]
    struct Location {
        uri: String,
    }
    let Ok(Hint {
        label: Label::Parts(parts),
    }) = serde_json::from_str(hint.get())
    else {
        return true;
    };
    !(parts.iter())
        .filter_map(|part| part.location.as_ref())
        .any(|at| HELPERS.iter().any(|helper| at.uri.ends_with(helper)))
}

/// The function that holds a component's instance script and markup in its projection.
const RENDER: &str = "$$render";

/// The calls of `result`, with those in a component's markup or at the top of its script as the
/// component's own, as TypeScript names those at the top of a module by its file.
fn named_calls(result: &RawValue) -> Option<Box<RawValue>> {
    #[derive(Deserialize)]
    struct Caller {
        name: String,
        uri: Uri,
    }
    let mut calls: Vec<Object> = serde_json::from_str(result.get()).ok()?;
    for end in calls.iter_mut().filter_map(|call| call.get_mut("from")) {
        let Ok(caller) = serde_json::from_str::<Caller>(end.get()) else {
            continue;
        };
        if caller.name != RENDER || !components(caller.uri.as_str()) {
            continue;
        }
        let file = uri_to_file_path(&caller.uri)?;
        let mut item: Object = serde_json::from_str(end.get()).ok()?;
        let file = file.file_name()?.to_string_lossy();
        item.insert(
            "name".to_owned(),
            serde_json::value::to_raw_value(&file).ok()?,
        );
        let kind = serde_json::value::to_raw_value(&SymbolKind::Module).ok()?;
        item.insert("kind".to_owned(), kind);
        *end = raw(&item)?;
    }
    serde_json::value::to_raw_value(&calls).ok()
}

/// The symbols of `result` that the documents declare. `outline`: they are one document's, which
/// does not list the component it is.
fn written_symbols(result: &RawValue, outline: bool) -> Option<Box<RawValue>> {
    let symbols: Vec<Object> = serde_json::from_str(result.get()).ok()?;
    let mut kept = Vec::with_capacity(symbols.len());
    keep_symbols(symbols, outline, &mut kept);
    serde_json::value::to_raw_value(&kept).ok()
}

fn keep_symbols(symbols: Vec<Object>, outline: bool, kept: &mut Vec<Object>) {
    let text = |symbol: &Object, member: &str| {
        let value = symbol.get(member)?;
        serde_json::from_str::<String>(value.get()).ok()
    };
    for mut symbol in symbols {
        let children = (symbol.get("children"))
            .and_then(|children| serde_json::from_str::<Vec<Object>>(children.get()).ok());
        let name = text(&symbol, "name").unwrap_or_default();
        if name == RENDER {
            keep_symbols(children.unwrap_or_default(), outline, kept);
            continue;
        }
        // Only a component has a projection.
        let written = (symbol.get("location")).is_some_and(|place| !is_in_component(place));
        let helper = !written
            && (["$$", "__sveltets_", "__rsvelte_"].iter()).any(|start| name.starts_with(start));
        if helper || (outline && name.ends_with(SUFFIX)) {
            continue;
        }
        if let Some(children) = children {
            let mut own = Vec::with_capacity(children.len());
            keep_symbols(children, outline, &mut own);
            if let Ok(own) = serde_json::value::to_raw_value(&own) {
                symbol.insert("children".to_owned(), own);
            }
        }
        if text(&symbol, "containerName").as_deref() == Some(RENDER)
            && let Ok(script) = RawValue::from_string(r#""script""#.to_owned())
        {
            symbol.insert("containerName".to_owned(), script);
        }
        kept.push(symbol);
    }
}

/// `value` with each component's default export under the component's name, where it names one.
/// The checker reads the `data` of an item again, so that stays.
fn without_suffix(value: &RawValue) -> Option<Box<RawValue>> {
    let text = value.get();
    if !text.contains(SUFFIX) {
        return None;
    }
    if let Ok(mut object) = serde_json::from_str::<Object>(text) {
        for (name, member) in &mut object {
            if name != "data"
                && let Some(renamed) = without_suffix(member)
            {
                *member = renamed;
            }
        }
        return raw(&object);
    }
    if let Ok(mut items) = serde_json::from_str::<Vec<Box<RawValue>>>(text) {
        for item in &mut items {
            if let Some(renamed) = without_suffix(item) {
                *item = renamed;
            }
        }
        return serde_json::value::to_raw_value(&items).ok();
    }
    RawValue::from_string(text.replace(SUFFIX, "")).ok()
}

#[cfg(test)]
mod tests;
