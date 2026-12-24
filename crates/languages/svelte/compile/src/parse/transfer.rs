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
use self::shapes::{Shape, Shapes};

/// A parsed tree's tokens, which print as its JSON or hand it to JavaScript as [`Tables`].
#[derive(Debug)]
pub struct Transfer {
    tokens: Vec<u32>,
    /// A JSON array of the literals, in the order of their indexes.
    literals: String,
    /// Where each literal starts in [`Self::literals`].
    literal_starts: Vec<u32>,
    kind_names: Vec<&'static str>,
    /// Each object's keys, one object after another, in the order of their indexes.
    keys: Vec<Cow<'static, str>>,
    /// Where each object's keys start in [`Self::keys`], and where the last ends.
    key_starts: Vec<u32>,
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

const fn tagged(number: u32, tag: u32) -> u32 {
    assert!(number <= LARGEST, "a tree too large for its tokens");
    (number << 3) | tag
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

impl Mark {
    /// The place of the first token written after it.
    pub(super) const fn at(self) -> usize {
        self.tokens
    }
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
    shapes: Box<Shapes>,
    /// The shape of each object's keys: only those an object has, not the shorter ones it
    /// passed on the way.
    objects: Vec<u32>,
    frames: Vec<Frame>,
    /// The tokens of a location and of its places, without and with `character`, once written.
    locations: [Option<[u32; 2]>; 2],
}

impl Builder {
    /// A builder for the tree of a component of `source_length` bytes, sized so that most of its
    /// tables grow once or not at all.
    pub(super) fn new(source_length: usize) -> Self {
        // Measured over the corpus: half as many tokens again as bytes, as many bytes of
        // literals, and a literal for every ten bytes.
        let mut literals = String::with_capacity(source_length + source_length / 2);
        literals.push('[');
        Self {
            tokens: Vec::with_capacity(source_length + source_length / 2),
            staging: CodeBuffer::new(),
            literals,
            literal_starts: Vec::with_capacity(source_length / 16),
            kinds: FxHashMap::with_capacity_and_hasher(SMALL, rustc_hash::FxBuildHasher),
            kind_places: Places::new(),
            kind_names: Vec::with_capacity(SMALL),
            shapes: Shapes::take(),
            objects: Vec::with_capacity(SMALL),
            frames: Vec::with_capacity(SMALL),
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
            self.object_token(frame.count)
        } else {
            tagged(frame.count, ARRAY)
        };
    }

    /// The token of an object of `shape`.
    fn object_token(&mut self, shape: u32) -> u32 {
        tagged(self.shapes.object(shape, &mut self.objects), OBJECT)
    }

    /// Before a value of the open object.
    pub(super) fn key(&mut self, key: &'static str) {
        let shape = self.shapes.after(self.open_shape(), key);
        self.set_open_shape(shape);
    }

    /// A key that is no constant, such as a name the component chose.
    pub(super) fn dynamic_key(&mut self, key: &str) {
        let shape = self.shapes.after_dynamic(self.open_shape(), key);
        self.set_open_shape(shape);
    }

    /// The shape of the open object's keys so far.
    pub(super) fn open_shape(&self) -> u32 {
        self.frames.last().expect("an object is open").count
    }

    fn set_open_shape(&mut self, shape: u32) {
        self.frames.last_mut().expect("an object is open").count = shape;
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
            let mut keys = Vec::new();
            self.shapes
                .push_keys(self.objects[(tokens[0] >> 3) as usize], &mut keys);
            let mut at = 1;
            for each in keys {
                if each == key {
                    kept = tokens[at];
                    break;
                }
                at = skip(&self.shapes.list, &self.objects, tokens, at);
            }
        }
        self.tokens.truncate(mark.tokens);
        self.tokens.push(kept);
    }

    pub(super) fn finish(mut self) -> Transfer {
        debug_assert!(self.frames.is_empty(), "every object and array is closed");
        close_array(&mut self.literals);
        // Measured over the corpus: about five keys for each object.
        let mut keys = Vec::with_capacity(self.objects.len() * 6);
        let mut key_starts = Vec::with_capacity(self.objects.len() + 1);
        for &shape in &self.objects {
            key_starts.push(keys.len() as u32);
            self.shapes.push_keys(shape, &mut keys);
        }
        key_starts.push(keys.len() as u32);
        Shapes::keep(self.shapes);
        Transfer {
            tokens: self.tokens,
            literals: self.literals,
            literal_starts: self.literal_starts,
            kind_names: self.kind_names,
            keys,
            key_starts,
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

mod places;
mod shapes;
mod splice;
mod tables;
#[cfg(test)]
mod tests;
