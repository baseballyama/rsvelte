//! The shapes of objects' keys, which each thread keeps across the trees it writes: a tree's
//! objects take a few hundred shapes, nearly all of them those of the trees before it.

use std::borrow::Cow;
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustc_hash::FxHashMap;

use super::places::Places;
use super::{NONE, SMALL};

/// A list of keys: the shape before its last key, and that key.
#[derive(Debug)]
pub(super) struct Shape {
    pub(super) parent: u32,
    pub(super) key: Cow<'static, str>,
    pub(super) length: u32,
    /// Its index among the shapes objects have, once an object has it.
    object: u32,
    /// Its last transition by a constant key: where the key's text is, and the shape it led to.
    /// Nodes of a type take their keys in the same order, so this answers most without hashing.
    last: (usize, usize, u32),
}

/// The keys of an object, in order, and their list as JavaScript reads it: a JSON array.
#[derive(Debug)]
pub(super) struct Keys {
    pub(super) keys: Vec<Cow<'static, str>>,
    pub(super) json: Box<str>,
}

/// The keys of the shapes objects have, by their index, which the trees of one [`Shapes`] share
/// with whatever reads them, on any thread: a reader that kept those of an `epoch` asks only for
/// the ones after.
#[derive(Debug)]
pub(in crate::parse) struct Objects {
    pub(super) epoch: u32,
    keys: Mutex<Vec<Keys>>,
}

impl Objects {
    pub(super) fn keys(&self) -> MutexGuard<'_, Vec<Keys>> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Numbers each [`Objects`], from 1, so that no two a process makes share an epoch.
static EPOCHS: AtomicU32 = AtomicU32::new(1);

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
    /// The shape of each object index.
    pub(super) by_object: Vec<u32>,
    pub(super) objects: Arc<Objects>,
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
            by_object: Vec::with_capacity(SMALL),
            objects: Arc::new(Objects {
                epoch: EPOCHS.fetch_add(1, Ordering::Relaxed),
                keys: Mutex::new(Vec::with_capacity(SMALL)),
            }),
        }
    }

    /// The thread's shapes, for one more tree.
    pub(super) fn take() -> Box<Self> {
        KEPT.take()
            .filter(|shapes| shapes.list.len() < MOST)
            .unwrap_or_else(|| Box::new(Self::new()))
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

    /// The index of `shape` among the shapes objects have, which it joins the first time.
    pub(super) fn object(&mut self, shape: u32) -> u32 {
        let index = self.list[shape as usize].object;
        if index != NONE {
            return index;
        }
        let index = self.by_object.len() as u32;
        self.by_object.push(shape);
        self.list[shape as usize].object = index;
        let mut keys = Vec::new();
        let mut at = shape;
        while at != 0 {
            let of = &self.list[at as usize];
            keys.push(of.key.clone());
            at = of.parent;
        }
        keys.reverse();
        let mut json = String::from("[");
        for (index, key) in keys.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push('"');
            for character in key.chars() {
                match character {
                    '"' => json.push_str("\\\""),
                    '\\' => json.push_str("\\\\"),
                    other => json.push(other),
                }
            }
            json.push('"');
        }
        json.push(']');
        self.objects.keys().push(Keys {
            keys,
            json: json.into_boxed_str(),
        });
        index
    }
}
