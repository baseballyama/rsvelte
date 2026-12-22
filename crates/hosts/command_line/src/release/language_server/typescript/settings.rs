//! The editor's settings, which the checker reads as its own, with the `js/ts` section naming the
//! tsconfig the checker opens. The checker asks for them once and reads a change only from the
//! settings in `workspace/didChangeConfiguration`, which an editor that answers requests for them
//! leaves out.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Deserialize;
use serde_json::value::RawValue;

use super::{CONFIG, Object, raw};
use crate::release::language_server::rpc::{Id, Message};

/// The sections the checker reads its settings from.
const SECTIONS: &[&str] = &["js/ts", "typescript", "javascript", "editor"];

/// Where a message goes.
pub(super) enum Route {
    Editor(Message),
    Checker(Message),
}

/// The configuration requests the editor has yet to answer.
pub(super) struct Settings {
    /// Whether the editor answers `workspace/configuration`.
    editor_answers: bool,
    asked: Mutex<Asked>,
}

#[derive(Default)]
struct Asked {
    /// What each answer is for, by the request's id.
    by_id: HashMap<Id, Answer>,
    /// The number of requests this server asked itself.
    own: u64,
}

/// What the editor's answer to a configuration request is for.
enum Answer {
    /// The checker's request for these sections.
    Checker(Vec<Option<String>>),
    /// A change of the settings, which the checker reads in a notification.
    Changed,
}

impl Settings {
    pub(super) fn new(editor_answers: bool) -> Self {
        Self {
            editor_answers,
            asked: Mutex::default(),
        }
    }

    fn asked(&self) -> MutexGuard<'_, Asked> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the checker's `workspace/configuration` `request` goes: to the editor that answers
    /// it, else back to the checker with the settings it needs.
    pub(super) fn requested(&self, id: Id, request: Message) -> Route {
        let sections = sections(&request);
        if !self.editor_answers {
            return Route::Checker(answer(id, &sections, None));
        }
        self.asked().by_id.insert(id, Answer::Checker(sections));
        Route::Editor(request)
    }

    /// Where the editor's `workspace/didChangeConfiguration` goes: a request for the settings to
    /// the editor that answers it, else the settings it gives to the checker.
    pub(super) fn changed(&self, notification: &Message) -> Route {
        #[derive(Deserialize)]
        struct Changed {
            settings: Option<Object>,
        }
        if self.editor_answers {
            let id = {
                let mut asked = self.asked();
                asked.own += 1;
                let id = Id::String(format!("rsvelte{}", asked.own));
                asked.by_id.insert(id.clone(), Answer::Changed);
                id
            };
            let items: Vec<String> = (SECTIONS.iter())
                .map(|section| format!(r#"{{"section":"{section}"}}"#))
                .collect();
            let items = format!(r#"{{"items":[{}]}}"#, items.join(","));
            let mut request =
                Message::notification("workspace/configuration", RawValue::from_string(items).ok());
            request.id = Some(id);
            return Route::Editor(request);
        }
        let mut settings = (notification.parameters.as_deref())
            .and_then(|parameters| serde_json::from_str::<Changed>(parameters.get()).ok())
            .and_then(|changed| changed.settings)
            .unwrap_or_default();
        if let Some(typescript) = with_config(settings.get("js/ts").map(AsRef::as_ref)) {
            settings.insert("js/ts".to_owned(), typescript);
        }
        Route::Checker(change(&settings))
    }

    /// The checker's message for the editor's `answer`: the settings the checker asked for or
    /// reads as changed, or `answer` itself where the checker asked for something else.
    pub(super) fn answered(&self, answer: Message) -> Message {
        let asked = (answer.id.as_ref()).and_then(|id| self.asked().by_id.remove(id));
        match (asked, answer.id.clone()) {
            (Some(Answer::Checker(sections)), Some(id)) => {
                self::answer(id, &sections, answer.result.as_deref())
            }
            (Some(Answer::Changed), _) => {
                let sections: Vec<Option<String>> =
                    SECTIONS.iter().map(|&s| Some(s.to_owned())).collect();
                let values = values(&sections, answer.result.as_deref()).unwrap_or_default();
                let settings = (SECTIONS.iter().map(|&s| s.to_owned()))
                    .zip(values)
                    .collect();
                change(&settings)
            }
            _ => answer,
        }
    }
}

/// The section of each item a `workspace/configuration` request asks for.
fn sections(request: &Message) -> Vec<Option<String>> {
    #[derive(Deserialize)]
    struct Configuration {
        items: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        section: Option<String>,
    }
    (request.parameters.as_deref())
        .and_then(|parameters| serde_json::from_str::<Configuration>(parameters.get()).ok())
        .map_or_else(Vec::new, |asked| {
            asked.items.into_iter().map(|item| item.section).collect()
        })
}

/// The answer to the checker's request `id` for `sections`, with their [`values`].
fn answer(id: Id, sections: &[Option<String>], editor: Option<&RawValue>) -> Message {
    let values = values(sections, editor).and_then(|v| serde_json::value::to_raw_value(&v).ok());
    Message::answer(id, values)
}

/// The value of each of `sections`: the editor's, where its answer gives one for each, and the
/// `js/ts` section [`with_config`].
fn values(sections: &[Option<String>], editor: Option<&RawValue>) -> Option<Vec<Box<RawValue>>> {
    let editor = editor
        .and_then(|answer| serde_json::from_str::<Vec<Box<RawValue>>>(answer.get()).ok())
        .filter(|answers| answers.len() == sections.len());
    (sections.iter().enumerate())
        .map(|(index, section)| {
            let given = editor.as_ref().and_then(|answers| answers.get(index));
            if section.as_deref() == Some("js/ts") {
                with_config(given.map(AsRef::as_ref))
            } else {
                given
                    .cloned()
                    .or_else(|| RawValue::from_string("null".to_owned()).ok())
            }
        })
        .collect()
}

/// The `js/ts` settings `given`, which open [`CONFIG`] for a project.
fn with_config(given: Option<&RawValue>) -> Option<Box<RawValue>> {
    let mut settings = given
        .and_then(|given| serde_json::from_str::<Object>(given.get()).ok())
        .unwrap_or_default();
    let config = RawValue::from_string(format!("\"{CONFIG}\"")).ok()?;
    settings.insert("customConfigFileName".to_owned(), config);
    raw(&settings)
}

/// The checker's `workspace/didChangeConfiguration` of `settings`, by their section.
fn change(settings: &Object) -> Message {
    let parameters = raw(settings)
        .and_then(|settings| RawValue::from_string(format!(r#"{{"settings":{settings}}}"#)).ok());
    Message::notification("workspace/didChangeConfiguration", parameters)
}

#[cfg(test)]
mod tests;
