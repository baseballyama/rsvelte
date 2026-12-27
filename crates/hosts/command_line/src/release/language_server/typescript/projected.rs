//! The checker's answers without what only the projections have: the helpers they call, and the
//! suffix that keeps a component's default export apart from the component's own names.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;
use serde_json::value::RawValue;

use super::{Object, raw};
use crate::release::language_server::rpc::{Id, Message};

/// The suffix of the name of a component's default export.
const SUFFIX: &str = "__SvelteComponent_";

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
    asked: Mutex<HashMap<Id, Listed>>,
}

enum Listed {
    Completions,
    Hints,
}

impl Projected {
    /// Keeps the id of the editor's `request` for a list.
    pub(super) fn ask(&self, request: &Message) {
        let listed = match request.method.as_deref() {
            Some("textDocument/completion") => Listed::Completions,
            Some("textDocument/inlayHint") => Listed::Hints,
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
            (Some(Listed::Completions), Some(result)) => {
                written_items(result, is_written_completion)
            }
            (Some(Listed::Hints), Some(result)) => written(result, is_written_hint),
            _ => None,
        };
        if kept.is_some() {
            answer.result = kept;
        }
        Self::renamed(answer)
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

/// The array `list` with the items that are `kept`.
fn written(list: &RawValue, kept: impl Fn(&RawValue) -> bool) -> Option<Box<RawValue>> {
    let mut items: Vec<&RawValue> = serde_json::from_str(list.get()).ok()?;
    items.retain(|item| kept(item));
    serde_json::value::to_raw_value(&items).ok()
}

/// Whether a completion is not a name that only projections and their helpers declare.
fn is_written_completion(item: &RawValue) -> bool {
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
    let Ok(item) = serde_json::from_str::<Item<'_>>(item.get()) else {
        return true;
    };
    if item.data.is_some_and(|data| data.source.is_some()) {
        return true;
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
