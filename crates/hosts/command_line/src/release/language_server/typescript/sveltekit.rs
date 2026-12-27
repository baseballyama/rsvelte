//! `SvelteKit`'s route, hooks and params files, whose untyped exports the type check reads with
//! the types `SvelteKit` gives them. The checker gets their texts with those types too. Every
//! message to it and from it passes here, so that each side counts positions in its own text.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use oxc_language_server::uri_utils::uri_to_file_path;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_check::{Insertion, kit_insertions};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tower_lsp_server::gen_lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams, Position,
    Range, TextDocumentContentChangeEvent, Uri,
};

use super::{Object, raw};
use crate::release::language_server::convert;
use crate::release::language_server::router::document_of;
use crate::release::language_server::rpc::{Id, Message};

/// The open files with inserted types, and what the checker is asked about.
#[derive(Default)]
pub(super) struct SvelteKit {
    open: Mutex<HashMap<PathBuf, Arc<Typed>>>,
    /// Each request on such a file, or while one is open, until the checker answers it.
    asked: Mutex<HashMap<Id, Asked>>,
}

struct Asked {
    /// The file whose places the answer gives without naming it.
    file: Option<Arc<Typed>>,
    lists: Lists,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lists {
    /// Items that name no other file.
    Completions,
    /// Token positions, each relative to the one before.
    Tokens,
    Places,
}

/// A file with inserted types.
struct Typed {
    source: String,
    insertions: Vec<Insertion>,
    shifts: Vec<Shift>,
}

/// An insertion as positions see it; none has a line break.
struct Shift {
    /// Where it is, in the source.
    at: Position,
    /// Its length in UTF-16 code units.
    length: u32,
    /// Whether the place where it is belongs to the text after it.
    before_name: bool,
}

/// Which side's positions a message gets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    Checker,
    Editor,
}

impl SvelteKit {
    /// The `message` as the checker reads it.
    pub(super) fn to_checker(&self, mut message: Message) -> Message {
        let parameters = message.parameters.as_deref();
        match message.method.as_deref() {
            Some("textDocument/didOpen") => {
                let opened = read::<DidOpenTextDocumentParams>(parameters);
                if let Some(mut opened) = opened
                    && let Some(text) =
                        self.typed(&opened.text_document.uri, &opened.text_document.text)
                {
                    opened.text_document.text = text;
                    message.parameters = written(&opened);
                }
                return message;
            }
            Some("textDocument/didChange") => {
                let changed = read::<DidChangeTextDocumentParams>(parameters);
                // The editor sends each change whole.
                if let Some(mut changed) = changed
                    && let Some(
                        TextDocumentContentChangeEvent::TextDocumentContentChangeWholeDocument(
                            change,
                        ),
                    ) = changed.content_changes.last_mut()
                    && let Some(text) = self.typed(
                        &changed.text_document.text_document_identifier.uri,
                        &change.text,
                    )
                {
                    change.text = text;
                    message.parameters = written(&changed);
                }
                return message;
            }
            Some("textDocument/didClose") => {
                if let Some(closed) = read::<DidCloseTextDocumentParams>(parameters)
                    && let Some(path) = path_of(&closed.text_document.uri)
                {
                    self.open().remove(&path);
                }
                return message;
            }
            _ => {}
        }
        if self.open().is_empty() {
            return message;
        }
        let file = subject(&message).and_then(|path| self.open().get(&path).cloned());
        if let Some(id) = message.id.clone() {
            let lists = match message.method.as_deref() {
                Some("textDocument/completion" | "completionItem/resolve") => Lists::Completions,
                Some(method) if method.starts_with("textDocument/semanticTokens") => Lists::Tokens,
                _ => Lists::Places,
            };
            let asked = Asked {
                file: file.clone(),
                lists,
            };
            (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).insert(id, asked);
        }
        if let Some(parameters) = message.parameters.as_deref()
            && let Moved::To(moved) = self.moved(parameters, file.as_deref(), To::Checker)
        {
            message.parameters = Some(moved);
        }
        message
    }

    /// The checker's `message` as the editor reads it.
    pub(super) fn to_editor(&self, mut message: Message) -> Message {
        let asked = (message.id.as_ref())
            .filter(|_| message.method.is_none())
            .and_then(|id| (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).remove(id));
        let (Some(asked), Some(result)) = (asked, message.result.as_deref()) else {
            return message;
        };
        let file = asked.file.as_deref();
        let moved = match (asked.lists, file) {
            (Lists::Completions | Lists::Tokens, None) => return message,
            (Lists::Tokens, Some(file)) => file.tokens(result).map_or(Moved::Stays, Moved::To),
            _ => self.moved(result, file, To::Editor),
        };
        match moved {
            Moved::Stays => {}
            Moved::To(result) => message.result = Some(result),
            Moved::Nowhere => return message.id.map_or_else(Message::default, Message::empty),
        }
        message
    }

    /// The text the checker reads for the file `uri` with `source`, where types are inserted.
    fn typed(&self, uri: &Uri, source: &str) -> Option<String> {
        let path = path_of(uri)?;
        let before = self.open().remove(&path);
        let typed = Typed::read(&path, source, before.as_deref())?;
        let text = typed.text();
        self.open().insert(path, Arc::new(typed));
        Some(text)
    }

    fn open(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Arc<Typed>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The file with inserted types that `uri` names.
    fn file(&self, uri: &str) -> Option<Arc<Typed>> {
        let path = path_of(&uri.parse().ok()?)?;
        self.open().get(&path).cloned()
    }

    /// `value` with its positions counted as the side `to` counts them. They are in `file`,
    /// except where the value names another.
    fn moved(&self, value: &RawValue, file: Option<&Typed>, to: To) -> Moved {
        let text = value.get();
        if text.starts_with('[') {
            let Ok(items) = serde_json::from_str::<Vec<&RawValue>>(text) else {
                return Moved::Stays;
            };
            let moved: Vec<Moved> = items
                .iter()
                .map(|item| self.moved(item, file, to))
                .collect();
            if moved.iter().all(|item| matches!(item, Moved::Stays)) {
                return Moved::Stays;
            }
            let kept: Vec<&RawValue> = (items.into_iter().zip(&moved))
                .filter_map(|(item, moved)| match moved {
                    Moved::Stays => Some(item),
                    Moved::To(moved) => Some(&**moved),
                    Moved::Nowhere => None,
                })
                .collect();
            return written(&kept).map_or(Moved::Stays, Moved::To);
        }
        if !text.starts_with('{') {
            return Moved::Stays;
        }
        if let Ok(range) = serde_json::from_str::<Exactly<Range>>(text) {
            return file.map_or(Moved::Stays, |file| file.range(range.0, to));
        }
        if let Ok(position) = serde_json::from_str::<Exactly<Position>>(text) {
            return file
                .and_then(|file| written(&file.position(position.0, to)))
                .map_or(Moved::Stays, Moved::To);
        }
        let Ok(mut object) = serde_json::from_str::<Object>(text) else {
            return Moved::Stays;
        };
        let named = named(&object);
        let own = named.as_deref().map(|uri| self.file(uri));
        let own = (own.as_ref()).map_or(file, |own| own.as_deref());
        let mut changed = false;
        for (name, member) in &mut object {
            let moved = match name.as_str() {
                // The checker's own, which it reads again.
                "data" => Moved::Stays,
                "originSelectionRange" => self.moved(member, file, to),
                "changes" => self.changes(member, to),
                _ => self.moved(member, own, to),
            };
            match moved {
                Moved::Stays => {}
                Moved::To(moved) => {
                    *member = moved;
                    changed = true;
                }
                Moved::Nowhere => return Moved::Nowhere,
            }
        }
        if !changed {
            return Moved::Stays;
        }
        raw(&object).map_or(Moved::Stays, Moved::To)
    }

    /// The edits of a workspace edit, by the file they change.
    fn changes(&self, changes: &RawValue, to: To) -> Moved {
        let Ok(mut changes) = serde_json::from_str::<Object>(changes.get()) else {
            return Moved::Stays;
        };
        for (uri, edits) in &mut changes {
            if let Moved::To(moved) = self.moved(edits, self.file(uri).as_deref(), to) {
                *edits = moved;
            }
        }
        raw(&changes).map_or(Moved::Stays, Moved::To)
    }
}

/// What becomes of a value with positions.
enum Moved {
    Stays,
    To(Box<RawValue>),
    /// It is in an insertion, which the editor does not have.
    Nowhere,
}

/// A `T` whose object has no member that a `T` has not.
struct Exactly<T>(T);

impl<'de> Deserialize<'de> for Exactly<Position> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Written {
            line: u32,
            character: u32,
        }
        let Written { line, character } = Written::deserialize(deserializer)?;
        Ok(Self(Position::new(line, character)))
    }
}

impl<'de> Deserialize<'de> for Exactly<Range> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Written {
            start: Exactly<Position>,
            end: Exactly<Position>,
        }
        let Written { start, end } = Written::deserialize(deserializer)?;
        Ok(Self(Range::new(start.0, end.0)))
    }
}

/// The URI of the file that the positions of `object` are in, where it names one.
fn named(object: &Object) -> Option<String> {
    let text = |value: &RawValue| serde_json::from_str::<String>(value.get()).ok();
    if let Some(uri) = object.get("uri").or_else(|| object.get("targetUri")) {
        return text(uri);
    }
    // A call's ranges are in the file of the function that calls.
    let holder = object.get("textDocument").or_else(|| object.get("from"))?;
    let holder: Object = serde_json::from_str(holder.get()).ok()?;
    text(holder.get("uri")?)
}

/// The file that a request is about.
fn subject(request: &Message) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct Parameters {
        item: Option<Item>,
        data: Option<Data>,
    }
    #[derive(Deserialize)]
    struct Item {
        uri: Uri,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        file_name: Option<PathBuf>,
        uri: Option<Uri>,
    }
    if let Some(uri) = document_of(request) {
        return path_of(&uri.parse().ok()?);
    }
    let given: Parameters = read(request.parameters.as_deref())?;
    match (given.item, given.data) {
        (Some(item), _) => path_of(&item.uri),
        (None, Some(data)) => (data.file_name).or_else(|| path_of(&data.uri?)),
        (None, None) => None,
    }
}

fn path_of(uri: &Uri) -> Option<PathBuf> {
    uri_to_file_path(uri).map(std::borrow::Cow::into_owned)
}

fn read<'a, T: Deserialize<'a>>(parameters: Option<&'a RawValue>) -> Option<T> {
    serde_json::from_str(parameters?.get()).ok()
}

fn written(value: &impl Serialize) -> Option<Box<RawValue>> {
    serde_json::value::to_raw_value(value).ok()
}

impl Typed {
    /// The file at `path` with `source`; `None` where nothing is inserted. A text that does not
    /// parse, as while the person writes, keeps the insertions of the text `before` it.
    fn read(path: &Path, source: &str, before: Option<&Self>) -> Option<Self> {
        let insertions = kit_insertions(path, source)
            .or_else(|| Some(before?.carried_to(source)))
            .filter(|insertions| !insertions.is_empty())?;
        let lines = convert::lines(source);
        let shifts = (insertions.iter())
            .map(|insertion| Shift {
                at: convert::range(&lines, Span::new(insertion.at, insertion.at)).start,
                length: insertion.text.encode_utf16().count() as u32,
                before_name: source[insertion.at as usize..]
                    .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$')),
            })
            .collect();
        Some(Self {
            source: source.to_owned(),
            insertions,
            shifts,
        })
    }

    /// The insertions of this text at their places in `source`, a later one; none where the
    /// change took the place of one.
    fn carried_to(&self, source: &str) -> Vec<Insertion> {
        let (old, new) = (self.source.as_bytes(), source.as_bytes());
        let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let most = old.len().min(new.len()) - start;
        let end = (old.iter().rev().zip(new.iter().rev()))
            .take(most)
            .take_while(|(a, b)| a == b)
            .count();
        let carried = self.insertions.iter().map(|insertion| {
            let at = insertion.at as usize;
            let at = if at <= start {
                at
            } else if at >= old.len() - end {
                at - old.len() + new.len()
            } else {
                return None;
            };
            Some(Insertion {
                at: at as u32,
                text: insertion.text.clone(),
            })
        });
        carried.collect::<Option<_>>().unwrap_or_default()
    }

    /// The text the checker reads.
    fn text(&self) -> String {
        let mut text = String::new();
        let mut from = 0;
        for insertion in &self.insertions {
            let at = insertion.at as usize;
            text.push_str(&self.source[from..at]);
            text.push_str(&insertion.text);
            from = at;
        }
        text.push_str(&self.source[from..]);
        text
    }

    fn position(&self, position: Position, to: To) -> Position {
        match to {
            To::Checker => self.in_text(position),
            To::Editor => self.in_source(position).0,
        }
    }

    /// Where the checker's text has `position` of the source.
    fn in_text(&self, position: Position) -> Position {
        let before = (self.shifts.iter()).filter(|shift| {
            shift.at.line == position.line
                && (shift.at.character < position.character
                    || (shift.at.character == position.character && shift.before_name))
        });
        let added: u32 = before.map(|shift| shift.length).sum();
        Position::new(position.line, position.character + added)
    }

    /// Where the source has `position` of the checker's text, and whether it is in an insertion
    /// or at one of its ends.
    fn in_source(&self, position: Position) -> (Position, bool) {
        let mut added = 0;
        for shift in self.shifts.iter().filter(|s| s.at.line == position.line) {
            let start = shift.at.character + added;
            if position.character < start {
                break;
            }
            if position.character <= start + shift.length {
                return (shift.at, true);
            }
            added += shift.length;
        }
        let character = position.character - added;
        (Position::new(position.line, character), false)
    }

    fn range(&self, range: Range, to: To) -> Moved {
        let moved = match to {
            To::Checker => Range::new(self.in_text(range.start), self.in_text(range.end)),
            To::Editor => {
                let (start, starts_in) = self.in_source(range.start);
                let (end, ends_in) = self.in_source(range.end);
                if starts_in && ends_in && start == end && range.start != range.end {
                    return Moved::Nowhere;
                }
                Range::new(start, end)
            }
        };
        written(&moved).map_or(Moved::Stays, Moved::To)
    }

    /// The semantic tokens of `result` that the source has.
    fn tokens(&self, result: &RawValue) -> Option<Box<RawValue>> {
        let mut result: Object = serde_json::from_str(result.get()).ok()?;
        let data: Vec<u32> = serde_json::from_str(result.get("data")?.get()).ok()?;
        let mut moved: Vec<u32> = Vec::with_capacity(data.len());
        let mut at = Position::new(0, 0);
        let mut last = Position::new(0, 0);
        for token in data.as_chunks::<5>().0 {
            let (line, character) = (token[0], token[1]);
            at = if line == 0 {
                Position::new(at.line, at.character + character)
            } else {
                Position::new(at.line + line, character)
            };
            let (start, _) = self.in_source(at);
            let (end, _) = self.in_source(Position::new(at.line, at.character + token[2]));
            if start == end {
                continue;
            }
            let line = start.line - last.line;
            let character = if line == 0 {
                start.character - last.character
            } else {
                start.character
            };
            moved.extend([
                line,
                character,
                end.character - start.character,
                token[3],
                token[4],
            ]);
            last = start;
        }
        result.insert("data".to_owned(), written(&moved)?);
        raw(&result)
    }
}

#[cfg(test)]
mod tests;
