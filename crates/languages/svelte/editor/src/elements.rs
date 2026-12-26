//! The elements, attributes and values the official Svelte language server describes, with the
//! documentation it shows for each.

use std::fmt::Write as _;

use rsvelte_kernel::source::packed::{Run, Text};
use vendor::data;

/// An element, attribute or value, as the server's HTML data describes it.
#[derive(Debug)]
pub(crate) struct Entry {
    name: Text,
    /// The data gives a description, which hover needs to show an attribute or a value.
    pub(crate) described: bool,
    description: Option<u16>,
    /// The browsers' support: one of [`data::BASELINE_IMAGES`] and its words.
    baseline: Option<(u8, u16)>,
    /// Rows of [`data::REFERENCES`]: each a name and a URL.
    references: Run,
}

#[derive(Debug)]
pub(crate) struct Attribute {
    pub(crate) entry: Entry,
    /// Rows of [`data::VALUES`].
    values: Run,
    /// The name of the set of values the attribute takes, such as `handler`; the values of one in
    /// [`data::VALUE_SETS`] are offered too.
    value_set: Option<Text>,
}

impl Attribute {
    pub(crate) fn value_set(&self) -> Option<&'static str> {
        self.value_set.map(|set| data::STRINGS.get(set))
    }
}

impl Entry {
    pub(crate) fn name(&self) -> &'static str {
        data::STRINGS.get(self.name)
    }

    /// Whether the entry is called `name`, ignoring ASCII case.
    fn is_named(&self, name: &str) -> bool {
        data::STRINGS
            .bytes(self.name)
            .eq_ignore_ascii_case(name.as_bytes())
    }

    /// The documentation the language service writes: the description, the browsers' support and
    /// the references, apart by blank lines; `None` when there is none of them.
    pub(crate) fn documentation(&self, markdown: bool) -> Option<String> {
        let mut out = String::new();
        if let Some(description) = self.description {
            out.push_str(data::STRINGS.get(data::TEXTS[usize::from(description)]));
        }
        if let Some((image, words)) = self.baseline {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            let words = data::STRINGS.get(data::TEXTS[usize::from(words)]);
            if markdown {
                out.push_str(data::STRINGS.get(data::BASELINE_IMAGES[usize::from(image)]));
                out.push_str(" _");
                out.push_str(words);
                out.push('_');
            } else {
                out.push_str(words);
            }
        }
        if !self.references.is_empty() {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            for (index, &(name, url)) in self.references.of(data::REFERENCES).iter().enumerate() {
                let (name, url) = (data::STRINGS.get(name), data::STRINGS.get(url));
                if index > 0 {
                    out.push_str(if markdown { " | " } else { "\n" });
                }
                if markdown {
                    // Writing to a `String` cannot fail.
                    _ = write!(out, "[{name}]({url})");
                } else {
                    _ = write!(out, "{name}: {url}");
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

/// Every element the server knows, in its order.
pub(crate) fn elements() -> impl Iterator<Item = &'static Entry> {
    data::TAGS.iter().map(|(entry, _)| entry)
}

/// The element named `name`, ignoring case; of two of one name, the last, as the server reads them.
pub(crate) fn element(name: &str) -> Option<&'static Entry> {
    (data::TAGS.iter().rev())
        .find(|(entry, _)| entry.is_named(name))
        .map(|(entry, _)| entry)
}

/// The own attributes of the element `tag`, ignoring case, as [`element`] finds it.
fn own_attributes(tag: &str) -> &'static [Attribute] {
    (data::TAGS.iter().rev())
        .find(|(entry, _)| entry.is_named(tag))
        .map_or(&[][..], |(_, attributes)| attributes.of(data::ATTRIBUTES))
}

/// The attributes an element `tag` takes, in the server's order: its own, then the global ones.
pub(crate) fn attributes(tag: &str) -> impl Iterator<Item = &'static Attribute> {
    let own = own_attributes(tag);
    // The server leaves the global attributes out of these two.
    let globals = if matches!(tag, "svelte:boundary" | "svelte:options") {
        &[][..]
    } else {
        data::GLOBAL_ATTRIBUTES
    };
    own.iter().chain(globals)
}

/// The values the attribute `attribute` of an element `tag` takes, in the server's order.
pub(crate) fn values(tag: &str, attribute: &str) -> impl Iterator<Item = &'static Entry> {
    let own = own_attributes(tag);
    (own.iter().chain(data::GLOBAL_ATTRIBUTES))
        .filter(move |a| a.entry.is_named(attribute))
        .flat_map(|a| {
            let set = (a.value_set)
                // The generator stores each distinct text once, so equal names are equal texts.
                .and_then(|set| data::VALUE_SETS.iter().find(|&&(other, _)| other == set))
                .map_or(&[][..], |(_, values)| values.of(data::VALUES));
            a.values.of(data::VALUES).iter().chain(set)
        })
}

/// Every character reference the server knows and the text it stands for, in its order.
pub(crate) fn entities() -> impl Iterator<Item = (&'static str, &'static str)> {
    (data::ENTITIES.iter()).map(|&(name, text)| (data::STRINGS.get(name), data::STRINGS.get(text)))
}

/// The character reference `name`, its `;` included, and the text it stands for.
pub(crate) fn entity(name: &str) -> Option<(&'static str, &'static str)> {
    (data::ENTITIES.iter())
        .find(|&&(entity, _)| data::STRINGS.is(entity, name))
        .map(|&(entity, text)| (data::STRINGS.get(entity), data::STRINGS.get(text)))
}

mod vendor {
    // Printed by `oracle.ts html-data`, one row a line.
    #[rustfmt::skip]
    pub(super) mod data;
}

#[cfg(test)]
mod tests;
