//! The shapes of objects' keys, which each thread keeps across the trees it writes: a tree's
//! objects take a few hundred shapes, nearly all of them those of the trees before it.

use std::borrow::Cow;
use std::cell::Cell;
use std::sync::Arc;

use rustc_hash::FxHashMap;

use super::places::Places;
use super::{NONE, SMALL};

/// A list of keys: the shape before its last key, and that key.
#[derive(Debug)]
pub(super) struct Shape {
    pub(super) parent: u32,
    pub(super) key: Cow<'static, str>,
    pub(super) length: u32,
    /// The tree that gave it an index among the shapes its objects have, and that index.
    object: (u32, u32),
    /// Its last transition by a constant key: where the key's text is, and the shape it led to.
    /// Nodes of a type take their keys in the same order, so this answers most without hashing.
    last: (usize, usize, u32),
    /// Its keys, once an object of a tree had them.
    keys: Option<Arc<Keys>>,
}

/// The keys of an object, in order, and their list as JavaScript reads it: its JSON text,
/// inside a JSON string.
#[derive(Debug)]
pub(in crate::parse) struct Keys {
    pub(super) keys: Vec<Cow<'static, str>>,
    pub(super) json: Box<str>,
}

impl Shape {
    const fn new(parent: u32, key: Cow<'static, str>, length: u32) -> Self {
        Self {
            parent,
            key,
            length,
            object: (0, NONE),
            last: (0, 0, 0),
            keys: None,
        }
    }
}

pub(super) struct Shapes {
    /// Each key's index, by its text: the constant keys and the kept others share one count.
    constant_keys: FxHashMap<&'static str, u32>,
    key_places: Places,
    /// The shape of an object whose first key is a constant: every object starts at the empty
    /// shape, whose one [`Shape::last`] the first keys of nodes and of their positions would
    /// keep taking from each other.
    first_keys: Places,
    dynamic_keys: FxHashMap<Box<str>, u32>,
    key_count: u32,
    /// The shape after a shape and a key's index.
    transitions: FxHashMap<(u32, u32), u32>,
    pub(super) list: Vec<Shape>,
    /// Counts the trees written, from 1.
    tree: u32,
}

/// Past this many shapes, which only keys a component chose reach, a thread starts again.
const MOST: usize = 1 << 13;

thread_local! {
    static KEPT: Cell<Option<Box<Shapes>>> = const { Cell::new(None) };
}

impl Shapes {
    fn new() -> Self {
        let mut shapes = Vec::with_capacity(SMALL);
        shapes.push(Shape::new(0, Cow::Borrowed(""), 0));
        Self {
            constant_keys: FxHashMap::default(),
            key_places: Places::new(),
            first_keys: Places::new(),
            dynamic_keys: FxHashMap::default(),
            key_count: 0,
            transitions: FxHashMap::default(),
            list: shapes,
            tree: 0,
        }
    }

    /// The thread's shapes, for one more tree.
    pub(super) fn take() -> Box<Self> {
        let mut shapes = KEPT
            .take()
            .filter(|shapes| shapes.list.len() < MOST && shapes.tree < u32::MAX)
            .unwrap_or_else(|| Box::new(Self::new()));
        shapes.tree += 1;
        shapes
    }

    /// Gives the shapes back to the thread, for its next tree.
    pub(super) fn keep(shapes: Box<Self>) {
        KEPT.set(Some(shapes));
    }

    /// The shape after `parent` and the constant `key`.
    pub(super) fn after(&mut self, parent: u32, key: &'static str) -> u32 {
        let place = (key.as_ptr() as usize, key.len());
        if parent == 0
            && let Some(shape) = self.first_keys.get(key)
        {
            return shape;
        }
        let (last_at, last_length, last_shape) = self.list[parent as usize].last;
        if (last_at, last_length) == place {
            return last_shape;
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
            self.list[parent as usize].last = (place.0, place.1, shape);
        }
        shape
    }

    /// The shape after `parent` and `key`, which is no constant.
    pub(super) fn after_dynamic(&mut self, parent: u32, key: &str) -> u32 {
        let index = self.key_index(key, None);
        self.transition(parent, index, || Cow::Owned(key.to_owned()))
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

    fn transition(
        &mut self,
        parent: u32,
        index: u32,
        key: impl FnOnce() -> Cow<'static, str>,
    ) -> u32 {
        let next = self.list.len() as u32;
        let shape = *self.transitions.entry((parent, index)).or_insert(next);
        if shape == next {
            let parent_length = self.list[parent as usize].length;
            self.list.push(Shape::new(parent, key(), parent_length + 1));
        }
        shape
    }

    /// The index of `shape` among the shapes of the tree's `objects`, which it joins the first
    /// time.
    pub(super) fn object(&mut self, shape: u32, objects: &mut Vec<u32>) -> u32 {
        let of = &mut self.list[shape as usize];
        if of.object.0 != self.tree {
            of.object = (self.tree, objects.len() as u32);
            objects.push(shape);
        }
        of.object.1
    }

    /// The keys of an object of `shape`.
    pub(super) fn keys(&mut self, shape: u32) -> Arc<Keys> {
        if let Some(keys) = &self.list[shape as usize].keys {
            return Arc::clone(keys);
        }
        let mut keys = Vec::new();
        let mut at = shape;
        while at != 0 {
            let of = &self.list[at as usize];
            keys.push(of.key.clone());
            at = of.parent;
        }
        keys.reverse();
        let mut json = String::from("\"[");
        for (index, key) in keys.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str("\\\"");
            for character in key.chars() {
                match character {
                    '"' => json.push_str("\\\\\\\""),
                    '\\' => json.push_str("\\\\\\\\"),
                    other => json.push(other),
                }
            }
            json.push_str("\\\"");
        }
        json.push_str("]\"");
        let keys = Arc::new(Keys {
            keys,
            json: json.into_boxed_str(),
        });
        self.list[shape as usize].keys = Some(Arc::clone(&keys));
        keys
    }
}
