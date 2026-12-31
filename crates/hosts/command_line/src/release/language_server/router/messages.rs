//! What the router reads off the messages it passes and writes into them.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use serde_json::value::RawValue;
use tower_lsp_server::gen_lsp_types::{CompletionItemKind, Range};

use super::{COMPLETE, Shape};
use crate::release::language_server::outline;
use crate::release::language_server::rpc::{Id, Message};

/// The URI of the document a request is on, if it names one.
pub(in crate::release::language_server) fn document_of(request: &Message) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct On {
        text_document: Document,
    }
    #[derive(Deserialize)]
    struct Document {
        uri: String,
    }
    let parameters = request.parameters.as_ref()?;
    let on: On = serde_json::from_str(parameters.get()).ok()?;
    Some(on.text_document.uri)
}

/// The answer to `initialize` of `answer` with the `capabilities` of `lent`; `None` where one of
/// them does not read as an answer.
pub(super) fn lend(
    answer: Option<&RawValue>,
    lent: Option<&RawValue>,
    capabilities: &[&str],
) -> Option<Box<RawValue>> {
    type Object = BTreeMap<String, Box<RawValue>>;
    let mut answer: Object = serde_json::from_str(answer?.get()).ok()?;
    let lent: Object = serde_json::from_str(lent?.get()).ok()?;
    let mut own: Object = serde_json::from_str(answer.get("capabilities")?.get()).ok()?;
    let mut lent: Object = serde_json::from_str(lent.get("capabilities")?.get()).ok()?;
    for capability in capabilities {
        if let Some(value) = lent.remove(*capability) {
            let value = match own.get(*capability) {
                Some(earlier) => merged(earlier, &value).unwrap_or(value),
                None => value,
            };
            own.insert((*capability).to_owned(), value);
        }
    }
    let own = serde_json::value::to_raw_value(&own).ok()?;
    answer.insert("capabilities".to_owned(), own);
    serde_json::value::to_raw_value(&answer).ok()
}

/// A capability two servers lend, as one: each list of both, such as the characters that trigger
/// completion, and each flag either sets; `None` where they are not both objects.
pub(super) fn merged(earlier: &RawValue, later: &RawValue) -> Option<Box<RawValue>> {
    type Object = BTreeMap<String, Box<RawValue>>;
    let mut earlier: Object = serde_json::from_str(earlier.get()).ok()?;
    let later: Object = serde_json::from_str(later.get()).ok()?;
    for (key, value) in later {
        let both = earlier.get(&key).and_then(|own| {
            if let (Ok(mut own), Ok(more)) = (
                serde_json::from_str::<Vec<String>>(own.get()),
                serde_json::from_str::<Vec<String>>(value.get()),
            ) {
                for item in more {
                    if !own.contains(&item) {
                        own.push(item);
                    }
                }
                return serde_json::value::to_raw_value(&own).ok();
            }
            let flags = serde_json::from_str::<bool>(own.get()).ok()?;
            let more = serde_json::from_str::<bool>(value.get()).ok()?;
            serde_json::value::to_raw_value(&(flags || more)).ok()
        });
        earlier.insert(key, both.unwrap_or(value));
    }
    serde_json::value::to_raw_value(&earlier).ok()
}

/// The attribute values that the markup's completion offers, which TypeScript offers again as the
/// string literals of the attribute's type.
#[derive(Default)]
struct Values(HashSet<String>);

impl Values {
    /// Whether no earlier item offers the value that the completion `item` does.
    fn is_new(&mut self, item: &RawValue) -> bool {
        #[derive(Deserialize)]
        struct Offered<'a> {
            #[serde(borrow)]
            label: Cow<'a, str>,
            kind: Option<CompletionItemKind>,
        }
        match serde_json::from_str::<Offered<'_>>(item.get()) {
            Ok(Offered {
                label,
                kind: Some(CompletionItemKind::Unit),
            }) => {
                self.0.insert(label.into_owned());
                true
            }
            Ok(Offered {
                label,
                kind: Some(CompletionItemKind::Constant),
            }) => !self.0.contains(&*label),
            _ => true,
        }
    }
}

/// The items of each answer in order as one list of `shape`; `None` where no answer lists items.
pub(super) fn joined(
    answers: impl Iterator<Item = Message>,
    shape: Shape,
) -> Option<Box<RawValue>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct List {
        #[serde(default)]
        is_incomplete: bool,
        items: Vec<Box<RawValue>>,
    }
    let mut items: Vec<Box<RawValue>> = Vec::new();
    let mut values = Values::default();
    let mut incomplete = false;
    let mut listed = false;
    for answer in answers {
        let Some(result) = answer.result else {
            continue;
        };
        if let Ok(list) = serde_json::from_str::<Vec<Box<RawValue>>>(result.get()) {
            items.extend(list);
        } else if let Ok(list) = serde_json::from_str::<List>(result.get()) {
            incomplete |= list.is_incomplete;
            items.extend(list.items.into_iter().filter(|item| values.is_new(item)));
        } else {
            continue;
        }
        listed = true;
    }
    if !listed {
        return None;
    }
    if matches!(shape, Shape::Outline)
        && let Some(nested) = outline::nested(&items)
    {
        return Some(nested);
    }
    let mut out = match shape {
        Shape::CompletionList => format!(r#"{{"isIncomplete":{incomplete},"items":["#),
        Shape::Array | Shape::Outline => "[".to_owned(),
    };
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(item.get());
    }
    out.push(']');
    if matches!(shape, Shape::CompletionList) {
        out.push('}');
    }
    RawValue::from_string(out).ok()
}

/// `diagnostics` with each message at a place once: the lint and the type check both report an
/// error that keeps the component from being read.
pub(super) fn distinct(mut diagnostics: Vec<&RawValue>) -> Vec<&RawValue> {
    #[derive(Deserialize, PartialEq, Eq, Hash)]
    struct Shown {
        range: Range,
        message: String,
    }
    let mut seen = HashSet::new();
    diagnostics.retain(|diagnostic| {
        serde_json::from_str::<Shown>(diagnostic.get()).map_or(true, |shown| seen.insert(shown))
    });
    diagnostics
}

/// Whether a `completionItem/resolve` is of an item that needs none.
pub(super) fn is_complete(request: &Message) -> bool {
    #[derive(Deserialize)]
    struct Item<'a> {
        #[serde(borrow)]
        data: Option<&'a str>,
    }
    (request.parameters.as_deref())
        .and_then(|item| serde_json::from_str::<Item<'_>>(item.get()).ok())
        .is_some_and(|item| item.data == Some(COMPLETE))
}

/// The id that a `$/cancelRequest` names.
pub(super) fn cancelled(message: &Message) -> Option<Id> {
    #[derive(Deserialize)]
    struct Cancel {
        id: Id,
    }
    let parameters = message.parameters.as_ref()?;
    serde_json::from_str::<Cancel>(parameters.get())
        .ok()
        .map(|cancel| cancel.id)
}

/// The parameters of a `$/cancelRequest` of `id`.
pub(super) fn cancellation(id: &Id) -> Option<Box<RawValue>> {
    let id = serde_json::to_string(id).ok()?;
    RawValue::from_string(format!(r#"{{"id":{id}}}"#)).ok()
}
