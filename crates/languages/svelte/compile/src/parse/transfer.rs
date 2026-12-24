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

use std::borrow::Cow;

use oxc_data_structures::code_buffer::{CodeBuffer, IndentChar};
use rustc_hash::FxHashMap;

use self::places::Places;

/// A parsed tree's tokens, which print as its JSON or hand it to JavaScript as [`Tables`].
#[derive(Debug)]
pub struct Transfer {
    tokens: Vec<u32>,
    /// A JSON array of the literals, in the order of their indexes.
    literals: String,
    /// Where each literal starts in [`Self::literals`].
    literal_starts: Vec<u32>,
    kind_names: Vec<&'static str>,
    shapes: Vec<Shape>,
    /// The shape of each object's keys, in the order of their indexes.
    objects: Vec<u32>,
}

/// A tree as JavaScript reads it: its tokens and the JSON arrays of its literals, node types and
/// objects' keys.
#[derive(Debug)]
pub struct Tables {
    pub tokens: Vec<u32>,
    pub literals: String,
    pub kinds: String,
    /// Each object's keys as the JSON text of an array of strings: the same text for the same
    /// keys, so that a reader can keep what it builds for each across trees.
    pub keys: String,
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
/// The size the small tables of a tree start at.
const SMALL: usize = 64;

/// The index in [`Builder::transitions`] of the type of `kind`, after every key's.
const fn typed(kind: u32) -> u32 {
    u32::MAX - kind
}

const fn tagged(number: u32, tag: u32) -> u32 {
    assert!(number <= LARGEST, "a tree too large for its tokens");
    (number << 3) | tag
}

/// A list of keys: the shape before its last key, and that key.
#[derive(Debug)]
struct Shape {
    parent: u32,
    key: Cow<'static, str>,
    length: u32,
    /// Its index among the shapes objects have, or [`NONE`].
    object: u32,
    /// Its last transition by a constant key: where the key's text is, and the shape it led to.
    /// Nodes of a type take their keys in the same order, so this answers most without hashing.
    last: (usize, usize, u32),
}

impl Shape {
    const fn new(parent: u32, key: Cow<'static, str>, length: u32) -> Self {
        Self {
            parent,
            key,
            length,
            object: NONE,
            last: (0, 0, 0),
        }
    }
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
    /// Each type's index, by its text: where the linker puts a constant differs between builds.
    kinds: FxHashMap<&'static str, u32>,
    kind_places: Places,
    kind_names: Vec<&'static str>,
    /// Each key's index, by its text: the constant keys and the kept others share one count.
    constant_keys: FxHashMap<&'static str, u32>,
    key_places: Places,
    /// The shape of an object whose first key is a constant: every object starts at the empty
    /// shape, whose one [`Shape::last`] the first keys of nodes and of their positions would
    /// keep taking from each other.
    first_keys: Places,
    dynamic_keys: FxHashMap<Box<str>, u32>,
    key_count: u32,
    /// The shape after a shape and a key's index, or after the key `type` and a type's
    /// [`typed`] index.
    transitions: FxHashMap<(u32, u32), u32>,
    shapes: Vec<Shape>,
    /// The shape of each object's keys: only those an object has, not the shorter ones it
    /// passed on the way.
    objects: Vec<u32>,
    frames: Vec<Frame>,
    /// Writes nothing, while a pass only reads what oxc's serializer visits.
    muted: bool,
    /// The tokens of a location and of its places, without and with `character`, once written.
    locations: [Option<[u32; 2]>; 2],
}

impl Builder {
    /// A builder for the tree of a component of `source_length` bytes, sized so that most of its
    /// tables grow once or not at all.
    pub(super) fn new(source_length: usize) -> Self {
        // Measured over the corpus: half as many tokens again as bytes, as many bytes of
        // literals, and a literal for every ten bytes.
        let mut shapes = Vec::with_capacity(SMALL);
        shapes.push(Shape::new(0, Cow::Borrowed(""), 0));
        let mut literals = String::with_capacity(source_length + source_length / 2);
        literals.push('[');
        Self {
            tokens: Vec::with_capacity(source_length + source_length / 2),
            staging: CodeBuffer::new(),
            literals,
            literal_starts: Vec::with_capacity(source_length / 16),
            kinds: FxHashMap::with_capacity_and_hasher(SMALL, rustc_hash::FxBuildHasher),
            kind_places: Places::new(),
            key_places: Places::new(),
            first_keys: Places::new(),
            kind_names: Vec::with_capacity(SMALL),
            constant_keys: FxHashMap::with_capacity_and_hasher(SMALL, rustc_hash::FxBuildHasher),
            dynamic_keys: FxHashMap::default(),
            key_count: 0,
            transitions: FxHashMap::with_capacity_and_hasher(SMALL, rustc_hash::FxBuildHasher),
            shapes,
            objects: Vec::with_capacity(SMALL),
            frames: Vec::with_capacity(SMALL),
            muted: false,
            locations: [None; 2],
        }
    }

    pub(super) const fn staging_mut(&mut self) -> &mut CodeBuffer {
        &mut self.staging
    }

    /// The JSON text oxc wrote of the value being written.
    pub(super) fn staged(&self) -> &str {
        self.staging.as_str()
    }

    /// Writes nothing until it is called with `false`.
    pub(super) const fn mute(&mut self, muted: bool) {
        self.muted = muted;
    }

    fn value(&mut self, token: u32) {
        if self.muted {
            return;
        }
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
        if self.muted {
            return;
        }
        let token = self.literal_token(json);
        self.value(token);
    }

    fn literal_token(&mut self, json: &str) -> u32 {
        let index = self.literal_starts.len() as u32;
        self.literal_starts.push(self.literals.len() as u32);
        self.literals.push_str(json);
        self.literals.push(',');
        tagged(index, LITERAL)
    }

    pub(super) fn null(&mut self) {
        self.value(NULL);
    }

    pub(super) fn boolean(&mut self, value: bool) {
        self.value(if value { TRUE } else { FALSE });
    }

    pub(super) fn integer(&mut self, number: u32) {
        if self.muted {
            return;
        }
        let token = self.integer_token(number);
        self.value(token);
    }

    fn integer_token(&mut self, number: u32) -> u32 {
        if number <= LARGEST {
            tagged(number, INTEGER)
        } else {
            self.literal_token(itoa::Buffer::new().format(number))
        }
    }

    /// A location: `start` and `end`, each a place of `line`, `column` and, when `character` is
    /// set, `character`. Nearly every node has one, so after the first its tokens are written
    /// without a key.
    pub(super) fn location(&mut self, start: [u32; 3], end: [u32; 3], character: bool) {
        if self.muted {
            return;
        }
        let fields = if character { 3 } else { 2 };
        if let Some([location, place]) = self.locations[usize::from(character)] {
            self.value(location);
            for place_numbers in [start, end] {
                self.tokens.push(place);
                for &number in &place_numbers[..fields] {
                    let token = self.integer_token(number);
                    self.tokens.push(token);
                }
            }
            return;
        }
        let at = self.tokens.len();
        self.object();
        for (key, numbers) in [("start", start), ("end", end)] {
            self.key(key);
            self.object();
            for (key, number) in ["line", "column", "character"]
                .into_iter()
                .zip(numbers)
                .take(fields)
            {
                self.key(key);
                self.integer(number);
            }
            self.end();
        }
        self.end();
        self.locations[usize::from(character)] = Some([self.tokens[at], self.tokens[at + 1]]);
    }

    /// A node's `type`, which many nodes share.
    pub(super) fn kind(&mut self, kind: &'static str) {
        if self.muted {
            return;
        }
        let index = if let Some(index) = self.kind_places.get(kind) {
            index
        } else {
            let next = self.kind_names.len() as u32;
            let index = *self.kinds.entry(kind).or_insert(next);
            if index == next {
                self.kind_names.push(kind);
            }
            self.kind_places.set(kind, index);
            index
        };
        self.value(tagged(index, KIND));
        if let Some(frame) = self.frames.last()
            && frame.object
        {
            let shape = self.typed(frame.count, index);
            self.set_open_shape(shape);
        }
    }

    /// The twin of `shape` that only objects of the type of `kind` reach: the same keys, but
    /// its own transitions, which the keys of one type of node follow almost every time.
    fn typed(&mut self, shape: u32, kind: u32) -> u32 {
        let next = self.shapes.len() as u32;
        let twin = *self.transitions.entry((shape, typed(kind))).or_insert(next);
        if twin == next {
            let of = &self.shapes[shape as usize];
            let twin = Shape::new(of.parent, of.key.clone(), of.length);
            self.shapes.push(twin);
        }
        twin
    }

    pub(super) fn object(&mut self) {
        self.open(true);
    }

    pub(super) fn array(&mut self) {
        self.open(false);
    }

    fn open(&mut self, object: bool) {
        if self.muted {
            return;
        }
        self.value(0);
        self.frames.push(Frame {
            at: self.tokens.len() - 1,
            count: 0,
            object,
        });
    }

    /// Closes the object or array opened last.
    pub(super) fn end(&mut self) {
        if self.muted {
            return;
        }
        let frame = self.frames.pop().expect("an object or array is open");
        self.tokens[frame.at] = if frame.object {
            let shape = &mut self.shapes[frame.count as usize];
            if shape.object == NONE {
                shape.object = self.objects.len() as u32;
                self.objects.push(frame.count);
            }
            tagged(shape.object, OBJECT)
        } else {
            tagged(frame.count, ARRAY)
        };
    }

    /// Before a value of the open object.
    pub(super) fn key(&mut self, key: &'static str) {
        if self.muted {
            return;
        }
        let place = (key.as_ptr() as usize, key.len());
        let parent = self.open_shape();
        if parent == 0
            && let Some(shape) = self.first_keys.get(key)
        {
            self.set_open_shape(shape);
            return;
        }
        let (last_at, last_length, last_shape) = self.shapes[parent as usize].last;
        if (last_at, last_length) == place {
            self.set_open_shape(last_shape);
            return;
        }
        let index = if let Some(index) = self.key_places.get(key) {
            index
        } else {
            let index = self.key_index(key, Some(key));
            self.key_places.set(key, index);
            index
        };
        let shape = self.transition(parent, index, || Cow::Borrowed(key));
        if parent == 0 {
            self.first_keys.set(key, shape);
        } else {
            self.shapes[parent as usize].last = (place.0, place.1, shape);
        }
    }

    /// A key that is no constant, such as a name the component chose.
    pub(super) fn dynamic_key(&mut self, key: &str) {
        if self.muted {
            return;
        }
        let index = self.key_index(key, None);
        let parent = self.open_shape();
        self.transition(parent, index, || Cow::Owned(key.to_owned()));
    }

    /// The index of a key's text, kept borrowed when the key is a constant.
    fn key_index(&mut self, key: &str, constant: Option<&'static str>) -> u32 {
        if let Some(&index) = self
            .constant_keys
            .get(key)
            .or_else(|| self.dynamic_keys.get(key))
        {
            return index;
        }
        let index = self.key_count;
        self.key_count += 1;
        match constant {
            Some(constant) => self.constant_keys.insert(constant, index),
            None => self.dynamic_keys.insert(key.into(), index),
        };
        index
    }

    fn open_shape(&self) -> u32 {
        self.frames.last().expect("an object is open").count
    }

    fn set_open_shape(&mut self, shape: u32) {
        self.frames.last_mut().expect("an object is open").count = shape;
    }

    /// Moves the open object from `parent` by the key of `index`, and returns the shape it took.
    fn transition(
        &mut self,
        parent: u32,
        index: u32,
        key: impl FnOnce() -> Cow<'static, str>,
    ) -> u32 {
        let next = self.shapes.len() as u32;
        let shape = *self.transitions.entry((parent, index)).or_insert(next);
        if shape == next {
            let parent_length = self.shapes[parent as usize].length;
            self.shapes
                .push(Shape::new(parent, key(), parent_length + 1));
        }
        self.set_open_shape(shape);
        shape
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
        if self.muted {
            return;
        }
        self.tokens.insert(mark.tokens, tagged(1, ARRAY));
    }

    /// Keeps of the object written since `mark` only the value of its `key`: a string or other
    /// scalar.
    pub(super) fn keep_field(&mut self, mark: Mark, key: &str) {
        if self.muted {
            return;
        }
        let tokens = &self.tokens[mark.tokens..];
        let mut kept = NULL;
        if tokens.first().is_some_and(|&token| token & 7 == OBJECT) {
            let keys = keys_of(&self.shapes, self.objects[(tokens[0] >> 3) as usize]);
            let mut at = 1;
            for id in keys {
                if self.shapes[id as usize].key == key {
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
        Transfer {
            tokens: self.tokens,
            literals: self.literals,
            literal_starts: self.literal_starts,
            kind_names: self.kind_names,
            shapes: self.shapes,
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

/// The shapes whose keys `shape`'s are, in order: each one's last key is one of them.
fn keys_of(shapes: &[Shape], shape: u32) -> Vec<u32> {
    let mut keys = Vec::new();
    push_keys(shapes, shape, &mut keys);
    keys
}

fn push_keys(shapes: &[Shape], mut shape: u32, keys: &mut Vec<u32>) {
    let start = keys.len();
    while shape != 0 {
        keys.push(shape);
        shape = shapes[shape as usize].parent;
    }
    keys[start..].reverse();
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
    /// Each object's keys, as shapes, one after another, and where each object's start.
    fn object_keys(&self) -> (Vec<u32>, Vec<u32>) {
        let mut keys = Vec::new();
        let mut starts = Vec::with_capacity(self.objects.len() + 1);
        for &shape in &self.objects {
            starts.push(keys.len() as u32);
            push_keys(&self.shapes, shape, &mut keys);
        }
        starts.push(keys.len() as u32);
        (keys, starts)
    }

    /// The tree as the JSON the official parser's tree prints as.
    #[must_use]
    pub fn json(&self) -> String {
        let keys = self.object_keys();
        let mut json = String::with_capacity(self.literals.len() + self.tokens.len() * 8);
        if !self.tokens.is_empty() {
            self.print(&keys, 0, &mut json);
        }
        json
    }

    /// The tree as JavaScript reads it.
    #[must_use]
    pub fn into_tables(self) -> Tables {
        let mut kinds = String::from("[");
        for kind in &self.kind_names {
            kinds.push('"');
            kinds.push_str(kind);
            kinds.push_str("\",");
        }
        close_array(&mut kinds);
        let (object_keys, starts) = self.object_keys();
        let mut keys = String::from("[");
        for object in starts.windows(2) {
            // Each list as JSON text, inside a JSON string.
            keys.push_str("\"[");
            for (index, &shape) in object_keys[object[0] as usize..object[1] as usize]
                .iter()
                .enumerate()
            {
                if index > 0 {
                    keys.push(',');
                }
                keys.push_str("\\\"");
                let key = &self.shapes[shape as usize].key;
                if key.contains(['"', '\\']) {
                    for character in key.chars() {
                        match character {
                            '"' => keys.push_str("\\\\\\\""),
                            '\\' => keys.push_str("\\\\\\\\"),
                            other => keys.push(other),
                        }
                    }
                } else {
                    keys.push_str(key);
                }
                keys.push_str("\\\"");
            }
            keys.push_str("]\",");
        }
        close_array(&mut keys);
        Tables {
            tokens: self.tokens,
            literals: self.literals,
            kinds,
            keys,
        }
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
    fn print(&self, keys: &(Vec<u32>, Vec<u32>), at: usize, json: &mut String) -> usize {
        let token = self.tokens[at];
        let number = token >> 3;
        let mut next = at + 1;
        match token & 7 {
            NULL => json.push_str("null"),
            TRUE => json.push_str("true"),
            FALSE => json.push_str("false"),
            INTEGER => json.push_str(itoa::Buffer::new().format(number)),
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
                let (object_keys, starts) = keys;
                let (start, end) = (starts[number as usize], starts[number as usize + 1]);
                for (index, &shape) in object_keys[start as usize..end as usize].iter().enumerate()
                {
                    if index > 0 {
                        json.push(',');
                    }
                    json.push('"');
                    json.push_str(&self.shapes[shape as usize].key);
                    json.push_str("\":");
                    next = self.print(keys, next, json);
                }
                json.push('}');
            }
        }
        next
    }
}

mod places;
#[cfg(test)]
mod tests;
