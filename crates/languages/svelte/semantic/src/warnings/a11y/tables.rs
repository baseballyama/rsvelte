//! Svelte's `a11y/constants.js` tables that depend on aria-query and axobject-query.

use rsvelte_kernel::source::packed::{Run, Strings, Text};

include!("../vendor/a11y.rs");

/// A list of names: a run of [`NAMES`].
#[derive(Clone, Copy)]
pub(super) struct Names(Run);

impl Names {
    pub(super) fn contains(self, name: &str) -> bool {
        STRINGS.contains(self.0.of(NAMES), name)
    }

    pub(super) fn iter(self) -> impl ExactSizeIterator<Item = &'static str> + Clone {
        STRINGS.iter(self.0.of(NAMES))
    }
}

/// An element and the attributes it must have, each with the value it must have if any.
#[derive(Clone, Copy)]
pub(super) struct Schema {
    tag: Text,
    /// Rows of [`ATTRIBUTES`].
    attributes: Run,
}

impl Schema {
    pub(super) fn tag(self) -> &'static str {
        STRINGS.get(self.tag)
    }

    pub(super) fn is(self, tag: &str) -> bool {
        STRINGS.is(self.tag, tag)
    }

    pub(super) fn attributes(self) -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
        (self.attributes.of(ATTRIBUTES).iter())
            .map(|&(name, value)| (STRINGS.get(name), value.map(|value| STRINGS.get(value))))
    }
}

/// A list of schemas: a run of [`SCHEMAS`].
#[derive(Clone, Copy)]
pub(super) struct Schemas(Run);

impl Schemas {
    pub(super) fn iter(self) -> impl Iterator<Item = Schema> {
        self.0.of(SCHEMAS).iter().copied()
    }
}

/// A map from a name to names: a run of [`MAPS`].
#[derive(Clone, Copy)]
pub(super) struct Map(Run);

impl Map {
    pub(super) fn get(self, key: &str) -> Option<Names> {
        (self.0.of(MAPS).iter())
            .find(|&&(name, _)| STRINGS.is(name, key))
            .map(|&(_, names)| names)
    }
}

/// A map from a name to a name: a run of [`PAIRS`].
#[derive(Clone, Copy)]
pub(super) struct Pairs(Run);

impl Pairs {
    pub(super) fn get(self, key: &str) -> Option<&'static str> {
        (self.0.of(PAIRS).iter())
            .find(|&&(name, _)| STRINGS.is(name, key))
            .map(|&(_, value)| STRINGS.get(value))
    }

    pub(super) fn iter(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        (self.0.of(PAIRS).iter()).map(|&(key, value)| (STRINGS.get(key), STRINGS.get(value)))
    }
}

/// The `props` and `requiredProps` of aria-query's role `name`.
pub(super) fn role(name: &str) -> Option<(Names, Names)> {
    (ROLES.iter())
        .find(|&&(role, ..)| STRINGS.is(role, name))
        .map(|&(_, props, required)| (props, required))
}

/// The type and the allowed values of aria-query's property `name`.
pub(super) fn property(name: &str) -> Option<(&'static str, Names)> {
    (PROPERTIES.iter())
        .find(|&&(property, ..)| STRINGS.is(property, name))
        .map(|&(_, kind, allowed)| (STRINGS.get(kind), allowed))
}

/// Each element schema with the roles of its AX objects.
pub(super) fn semantic_role_elements() -> impl Iterator<Item = (Schema, Names)> {
    SEMANTIC_ROLE_ELEMENTS.iter().copied()
}
