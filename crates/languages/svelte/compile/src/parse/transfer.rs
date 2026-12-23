//! The modern AST as tokens and tables, which JavaScript turns into objects several times faster
//! than `JSON.parse` reads the same tree's JSON, and which prints as that JSON.
//!
//! A token is a tag in its low three bits and a number above them:
//!
//! | Tag | Value                                                     |
//! | --- | --------------------------------------------------------- |
//! | 0   | `null`                                                    |
//! | 1   | `true`                                                    |
//! | 2   | `false`                                                   |
//! | 3   | the integer above the tag                                 |
//! | 4   | the literal of that index: a string or another number    |
//! | 5   | an array of that many values, which follow                |
//! | 6   | an object of the keys of that shape, whose values follow  |
//! | 7   | the node type of that index                               |
//!
//! A shape is a list of keys: the empty one, or another shape and one more key.

use std::fmt::Write;

use oxc_data_structures::code_buffer::{CodeBuffer, IndentChar};
use rustc_hash::FxHashMap;

/// A tree as [`Builder`] wrote it.
#[derive(Debug)]
pub struct Transfer {
    pub tokens: Vec<u32>,
    /// A JSON array of the literals, in the order of their indexes.
    pub literals: String,
    /// A JSON array of the node types, in the order of their indexes.
    pub kinds: String,
    /// A JSON array of each shape's keys, each a JSON array as JSON text: the same text for the
    /// same keys, so that a reader can keep what it builds for each across trees.
    pub keys: String,
    /// Where each literal starts in [`Self::literals`].
    literal_starts: Vec<u32>,
    kind_names: Vec<&'static str>,
    shapes: Vec<Shape>,
    key_names: Vec<Box<str>>,
    /// The shape of each object's keys, in the order of their indexes.
    objects: Vec<u32>,
}

const NULL: u32 = 0;
const TRUE: u32 = 1;
const FALSE: u32 = 2;
const INTEGER: u32 = 3;
const LITERAL: u32 = 4;
const ARRAY: u32 = 5;
const OBJECT: u32 = 6;
const KIND: u32 = 7;
/// The largest number above a tag.
const LARGEST: u32 = u32::MAX >> 3;
/// A shape no object has.
const NONE: u32 = u32::MAX;

const fn tagged(number: u32, tag: u32) -> u32 {
    assert!(number <= LARGEST, "a tree too large for its tokens");
    (number << 3) | tag
}

/// The shape before a key, the key, and how many keys it has.
#[derive(Clone, Copy, Debug)]
struct Shape {
    parent: u32,
    key: u32,
    length: u32,
}

/// An object or array being written.
struct Frame {
    /// Its token, which [`Builder::end`] fills in.
    at: usize,
    /// An object's shape so far, or how many elements an array has.
    count: u32,
    object: bool,
}

/// Where the output was, to read or take back what was written after it.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    tokens: usize,
    literals: usize,
    literal_count: usize,
    /// The open object's shape or array's length.
    count: Option<u32>,
}

/// Writes a tree's tokens and tables. oxc writes each string and number as its JSON text in
/// [`Self::staging_mut`], which [`Self::settle`] takes as one value.
pub(super) struct Builder {
    tokens: Vec<u32>,
    staging: CodeBuffer,
    literals: String,
    literal_starts: Vec<u32>,
    /// Each type's index, by where its text is: a type is a constant, so this hashes no text.
    kinds: FxHashMap<usize, u32>,
    kind_names: Vec<&'static str>,
    /// The keys that are no constants, kept to give each one place.
    dynamic_keys: rustc_hash::FxHashSet<Box<str>>,
    /// Each shape's last key.
    key_names: Vec<Box<str>>,
    /// The shape after a shape and a key, by where the key's text is.
    transitions: FxHashMap<(u32, usize, usize), u32>,
    shapes: Vec<Shape>,
    /// The shape of each object's keys: only those an object has, not the shorter ones it
    /// passed on the way.
    objects: Vec<u32>,
    /// Each shape's index in [`Self::objects`], if an object has it.
    object_of: Vec<u32>,
    /// Each shape's last transition: the place of its key, and the shape it led to. Nodes of a
    /// type take their keys in the same order, so this answers most before the map.
    last: Vec<(usize, usize, u32)>,
    frames: Vec<Frame>,
}

impl Builder {
    pub(super) fn new() -> Self {
        Self {
            tokens: Vec::new(),
            staging: CodeBuffer::new(),
            literals: String::from("["),
            literal_starts: Vec::new(),
            kinds: FxHashMap::default(),
            kind_names: Vec::new(),
            dynamic_keys: rustc_hash::FxHashSet::default(),
            // The empty shape's.
            key_names: vec![Box::from("")],
            transitions: FxHashMap::default(),
            // The empty shape.
            shapes: vec![Shape {
                parent: 0,
                key: 0,
                length: 0,
            }],
            objects: Vec::new(),
            object_of: vec![NONE],
            last: vec![(0, 0, 0)],
            frames: Vec::new(),
        }
    }

    pub(super) const fn staging_mut(&mut self) -> &mut CodeBuffer {
        &mut self.staging
    }

    /// The JSON text oxc wrote of the value being written.
    pub(super) fn staged(&self) -> &str {
        self.staging.as_str()
    }

    fn value(&mut self, token: u32) {
        if let Some(frame) = self.frames.last_mut()
            && !frame.object
        {
            frame.count += 1;
        }
        self.tokens.push(token);
    }

    /// Takes the value oxc wrote, if it wrote one.
    pub(super) fn settle(&mut self) {
        if self.staging.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.staging).into_string();
        match text.as_str() {
            "null" => self.value(NULL),
            "true" => self.value(TRUE),
            "false" => self.value(FALSE),
            literal => self.literal(literal),
        }
        self.staging = CodeBuffer::with_buffer_and_indent(text, IndentChar::Space, 0);
    }

    /// Forgets the value oxc wrote.
    pub(super) fn discard_staged(&mut self) {
        let text = std::mem::take(&mut self.staging).into_string();
        self.staging = CodeBuffer::with_buffer_and_indent(text, IndentChar::Space, 0);
    }

    /// A string or number, as its JSON text.
    pub(super) fn literal(&mut self, json: &str) {
        let index = self.literal_starts.len() as u32;
        self.literal_starts.push(self.literals.len() as u32);
        self.literals.push_str(json);
        self.literals.push(',');
        self.value(tagged(index, LITERAL));
    }

    pub(super) fn null(&mut self) {
        self.value(NULL);
    }

    pub(super) fn boolean(&mut self, value: bool) {
        self.value(if value { TRUE } else { FALSE });
    }

    pub(super) fn integer(&mut self, number: u32) {
        if number <= LARGEST {
            self.value(tagged(number, INTEGER));
        } else {
            self.literal(&number.to_string());
        }
    }

    /// A node's `type`, which many nodes share.
    pub(super) fn kind(&mut self, kind: &'static str) {
        let next = self.kind_names.len() as u32;
        let index = *self.kinds.entry(kind.as_ptr() as usize).or_insert(next);
        if index == next {
            self.kind_names.push(kind);
        }
        self.value(tagged(index, KIND));
    }

    pub(super) fn object(&mut self) {
        self.open(true);
    }

    pub(super) fn array(&mut self) {
        self.open(false);
    }

    fn open(&mut self, object: bool) {
        self.value(0);
        self.frames.push(Frame {
            at: self.tokens.len() - 1,
            count: 0,
            object,
        });
    }

    /// Closes the object or array opened last.
    pub(super) fn end(&mut self) {
        let frame = self.frames.pop().expect("an object or array is open");
        self.tokens[frame.at] = if frame.object {
            let shape = frame.count as usize;
            if self.object_of[shape] == NONE {
                self.object_of[shape] = self.objects.len() as u32;
                self.objects.push(frame.count);
            }
            tagged(self.object_of[shape], OBJECT)
        } else {
            tagged(frame.count, ARRAY)
        };
    }

    /// Before a value of the open object.
    pub(super) fn key(&mut self, key: &'static str) {
        self.transition(key);
    }

    /// A key that is no constant, such as a name the component chose.
    pub(super) fn dynamic_key(&mut self, key: &str) {
        if !self.dynamic_keys.contains(key) {
            self.dynamic_keys.insert(key.into());
        }
        let kept = self.dynamic_keys.get(key).expect("inserted above");
        // A boxed key stays where it is while the builder keeps it.
        let place = (kept.as_ptr() as usize, kept.len());
        self.transition_at(place, key);
    }

    fn transition(&mut self, key: &'static str) {
        self.transition_at((key.as_ptr() as usize, key.len()), key);
    }

    /// Two places of the same key make two shapes of the same keys, which read alike.
    fn transition_at(&mut self, (at, length): (usize, usize), key: &str) {
        let frame = self.frames.last_mut().expect("an object is open");
        let last = &mut self.last[frame.count as usize];
        if (last.0, last.1) == (at, length) {
            frame.count = last.2;
            return;
        }
        let next = self.shapes.len() as u32;
        let shape = *self
            .transitions
            .entry((frame.count, at, length))
            .or_insert(next);
        if shape == next {
            let parent = self.shapes[frame.count as usize];
            self.shapes.push(Shape {
                parent: frame.count,
                key: self.key_names.len() as u32,
                length: parent.length + 1,
            });
            self.key_names.push(key.into());
            self.object_of.push(NONE);
            self.last.push((0, 0, 0));
        }
        self.last[frame.count as usize] = (at, length, shape);
        frame.count = shape;
    }

    pub(super) fn mark(&self) -> Mark {
        Mark {
            tokens: self.tokens.len(),
            literals: self.literals.len(),
            literal_count: self.literal_starts.len(),
            count: self.frames.last().map(|frame| frame.count),
        }
    }

    /// The tokens written since `mark`.
    pub(super) fn since(&self, mark: Mark) -> &[u32] {
        &self.tokens[mark.tokens..]
    }

    /// Whether the one value written since `mark` is `null`, `false` or an empty array.
    pub(super) fn empty_since(&self, mark: Mark) -> bool {
        matches!(self.since(mark), [NULL | FALSE | ARRAY])
    }

    /// Takes back what was written since `mark`: whole values.
    pub(super) fn truncate(&mut self, mark: Mark) {
        self.tokens.truncate(mark.tokens);
        self.literals.truncate(mark.literals);
        self.literal_starts.truncate(mark.literal_count);
        if let (Some(frame), Some(count)) = (self.frames.last_mut(), mark.count) {
            frame.count = count;
        }
    }

    /// Puts the one value written since `mark` in an array.
    pub(super) fn wrap_since(&mut self, mark: Mark) {
        self.tokens.insert(mark.tokens, tagged(1, ARRAY));
    }

    /// Keeps of the object written since `mark` only the value of its `key`: a string or other
    /// scalar.
    pub(super) fn keep_field(&mut self, mark: Mark, key: &str) {
        let tokens = &self.tokens[mark.tokens..];
        let mut kept = NULL;
        if tokens.first().is_some_and(|&token| token & 7 == OBJECT) {
            let keys = keys_of(&self.shapes, self.objects[(tokens[0] >> 3) as usize]);
            let mut at = 1;
            for id in keys {
                if &*self.key_names[id as usize] == key {
                    kept = tokens[at];
                    break;
                }
                at = skip(&self.shapes, &self.objects, tokens, at);
            }
        }
        self.tokens.truncate(mark.tokens);
        self.tokens.push(kept);
    }

    pub(super) fn finish(mut self) -> Transfer {
        debug_assert!(self.frames.is_empty(), "every object and array is closed");
        close_array(&mut self.literals);
        let mut kinds = String::from("[");
        for kind in &self.kind_names {
            kinds.push('"');
            kinds.push_str(kind);
            kinds.push_str("\",");
        }
        close_array(&mut kinds);
        let mut keys = String::from("[");
        for &shape in &self.objects {
            // Each list as JSON text, inside a JSON string.
            keys.push_str("\"[");
            for (index, key) in keys_of(&self.shapes, shape).into_iter().enumerate() {
                if index > 0 {
                    keys.push(',');
                }
                keys.push_str("\\\"");
                for character in self.key_names[key as usize].chars() {
                    match character {
                        '"' => keys.push_str("\\\\\\\""),
                        '\\' => keys.push_str("\\\\\\\\"),
                        other => keys.push(other),
                    }
                }
                keys.push_str("\\\"");
            }
            keys.push_str("]\",");
        }
        close_array(&mut keys);
        Transfer {
            tokens: self.tokens,
            literals: self.literals,
            kinds,
            keys,
            literal_starts: self.literal_starts,
            kind_names: self.kind_names,
            shapes: self.shapes,
            key_names: self.key_names,
            objects: self.objects,
        }
    }
}

/// Ends a JSON array whose entries each end with a comma.
fn close_array(json: &mut String) {
    if json.ends_with(',') {
        json.pop();
    }
    json.push(']');
}

fn keys_of(shapes: &[Shape], mut shape: u32) -> Vec<u32> {
    let mut keys = Vec::new();
    while shape != 0 {
        let Shape { parent, key, .. } = shapes[shape as usize];
        keys.push(key);
        shape = parent;
    }
    keys.reverse();
    keys
}

/// The token after the value at `at`.
fn skip(shapes: &[Shape], objects: &[u32], tokens: &[u32], at: usize) -> usize {
    let token = tokens[at];
    let values = match token & 7 {
        ARRAY => token >> 3,
        OBJECT => shapes[objects[(token >> 3) as usize] as usize].length,
        _ => 0,
    };
    let mut next = at + 1;
    for _ in 0..values {
        next = skip(shapes, objects, tokens, next);
    }
    next
}

impl Transfer {
    /// The tree as the JSON the official parser's tree prints as.
    #[must_use]
    pub fn json(&self) -> String {
        let keys: Vec<Vec<u32>> = self
            .objects
            .iter()
            .map(|&shape| keys_of(&self.shapes, shape))
            .collect();
        let mut json = String::with_capacity(self.literals.len() + self.tokens.len() * 8);
        if !self.tokens.is_empty() {
            self.print(&keys, 0, &mut json);
        }
        json
    }

    fn literal(&self, index: usize) -> &str {
        let start = self.literal_starts[index] as usize;
        let end = self
            .literal_starts
            .get(index + 1)
            .map_or(self.literals.len() - 1, |&next| next as usize - 1);
        &self.literals[start..end]
    }

    /// Prints the value at `at`, and returns the token after it.
    fn print(&self, keys: &[Vec<u32>], at: usize, json: &mut String) -> usize {
        let token = self.tokens[at];
        let number = token >> 3;
        let mut next = at + 1;
        match token & 7 {
            NULL => json.push_str("null"),
            TRUE => json.push_str("true"),
            FALSE => json.push_str("false"),
            INTEGER => write!(json, "{number}").expect("a string takes any text"),
            LITERAL => json.push_str(self.literal(number as usize)),
            KIND => {
                json.push('"');
                json.push_str(self.kind_names[number as usize]);
                json.push('"');
            }
            ARRAY => {
                json.push('[');
                for index in 0..number {
                    if index > 0 {
                        json.push(',');
                    }
                    next = self.print(keys, next, json);
                }
                json.push(']');
            }
            _ => {
                json.push('{');
                for (index, &key) in keys[number as usize].iter().enumerate() {
                    if index > 0 {
                        json.push(',');
                    }
                    json.push('"');
                    json.push_str(&self.key_names[key as usize]);
                    json.push_str("\":");
                    next = self.print(keys, next, json);
                }
                json.push('}');
            }
        }
        next
    }
}

#[cfg(test)]
mod tests;
