//! The properties, at-rules, pseudo-classes and pseudo-elements the official Svelte language
//! server's CSS part knows, in the order it lists them, with the documentation it shows for each,
//! and the keywords it completes values with.

use std::fmt::Write as _;

use rsvelte_kernel::source::packed::{Run, Text};
use vendor::data;
pub(crate) use vendor::data::{
    BASIC_SHAPE_FUNCTIONS, BOX_KEYWORDS, COLOR_KEYWORDS, COLORS, GEOMETRY_BOX_KEYWORDS,
    IMAGE_FUNCTIONS, LINE_STYLE_KEYWORDS, LINE_WIDTH_KEYWORDS, POSITION_KEYWORDS,
    REPEAT_STYLE_KEYWORDS, SVG_ELEMENTS, TAG_NAMES, TIMING_FUNCTIONS, WIDE_FUNCTIONS,
    WIDE_KEYWORDS,
};

/// A property, an at-rule, a selector or a value, as the CSS data describes it.
#[derive(Debug)]
pub(crate) struct Entry {
    name: Text,
    /// Nonstandard or obsolete, which an editor strikes through.
    pub(crate) deprecated: bool,
    /// The warning before the description of an entry that is not standard.
    warning: Option<u16>,
    description: Option<u16>,
    /// The browsers' support, shown without a warning: one of [`data::BASELINE_IMAGES`] and its
    /// words.
    baseline: Option<(u8, u16)>,
    syntax: Option<u16>,
    /// Rows of [`data::REFERENCES`]: each a name and a URL.
    references: Run,
}

/// A property, with what completes its value.
#[derive(Debug)]
pub(crate) struct Property {
    pub(crate) entry: Entry,
    /// How likely it is used, from 0 to 99, which orders the completions.
    pub(crate) relevance: u8,
    /// Rows of [`data::RESTRICTIONS`]: the kinds of value it takes beyond its own, such as `color`
    /// or `length`.
    restrictions: Run,
    /// Rows of [`data::VALUES`].
    values: Run,
}

impl Property {
    pub(crate) fn restrictions(&self) -> impl Iterator<Item = &'static str> {
        data::STRINGS.iter(self.restrictions.of(data::RESTRICTIONS))
    }

    pub(crate) fn values(&self) -> &'static [Entry] {
        self.values.of(data::VALUES)
    }
}

impl Entry {
    pub(crate) fn name(&self) -> &'static str {
        data::STRINGS.get(self.name)
    }

    /// Whether the data gives it no status other than standard, as `isStandardProperty` reads it.
    pub(crate) const fn standard(&self) -> bool {
        self.warning.is_none()
    }

    /// The documentation the language service writes: the warning and the description, then the
    /// browsers' support, the syntax and the references, apart by blank lines; `None` without a
    /// description.
    pub(crate) fn documentation(&self, markdown: bool) -> Option<String> {
        let text = |index: u16| data::STRINGS.get(data::TEXTS[usize::from(index)]);
        let mut out = String::new();
        if let Some(warning) = self.warning {
            out.push_str(text(warning));
        }
        push_escaped(&mut out, text(self.description?), markdown);
        if let Some((image, words)) = self.baseline {
            out.push_str("\n\n");
            if markdown {
                out.push_str(data::STRINGS.get(data::BASELINE_IMAGES[usize::from(image)]));
                out.push_str(" _");
                out.push_str(text(words));
                out.push('_');
            } else {
                out.push_str(text(words));
            }
        }
        if let Some(syntax) = self.syntax {
            out.push_str("\n\nSyntax: ");
            push_escaped(&mut out, text(syntax), markdown);
        }
        let references = self.references.of(data::REFERENCES);
        if !references.is_empty() {
            out.push_str("\n\n");
            for (index, (name, url)) in references.iter().enumerate() {
                let (name, url) = (data::STRINGS.get(*name), data::STRINGS.get(*url));
                if index > 0 {
                    out.push_str(" | ");
                }
                // Writing to a `String` cannot fail.
                if markdown {
                    _ = write!(out, "[{name}]({url})");
                } else {
                    _ = write!(out, "{name}: {url}");
                }
            }
        }
        Some(out)
    }
}

/// `text`, with markdown's syntax escaped where it is shown as markdown.
fn push_escaped(out: &mut String, text: &str, markdown: bool) {
    if !markdown {
        out.push_str(text);
        return;
    }
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '(' | ')' | '#' | '+' | '-' | '.'
            | '!' => {
                out.push('\\');
                out.push(c);
            }
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

/// The property named `name`, in its case.
pub(crate) fn property(name: &str) -> Option<&'static Property> {
    let at = find(data::PROPERTY_ORDER, name, |at| {
        data::PROPERTIES[at].entry.name
    })?;
    Some(&data::PROPERTIES[at])
}

/// Every property, in the order the server lists them.
pub(crate) const fn properties() -> &'static [Property] {
    data::PROPERTIES
}

/// The at-rule named `name`, its `@` included.
pub(crate) fn at_rule(name: &str) -> Option<&'static Entry> {
    let at = find(data::AT_RULE_ORDER, name, |at| data::AT_RULES[at].name)?;
    Some(&data::AT_RULES[at])
}

/// Every at-rule, in the order the server lists them.
pub(crate) const fn at_rules() -> &'static [Entry] {
    data::AT_RULES
}

/// Every pseudo-class, in the order the server lists them.
pub(crate) const fn pseudo_classes() -> &'static [Entry] {
    data::PSEUDO_CLASSES
}

/// Every pseudo-element, in the order the server lists them.
pub(crate) const fn pseudo_elements() -> &'static [Entry] {
    data::PSEUDO_ELEMENTS
}

/// Whether the data knows the pseudo-element `name`, its `::` included.
pub(crate) fn is_pseudo_element(name: &str) -> bool {
    find(data::PSEUDO_ELEMENT_ORDER, name, |at| {
        data::PSEUDO_ELEMENTS[at].name
    })
    .is_some()
}

/// The index `order` holds for `name`, where `order` lists indices by the names `name_at` gives.
fn find(order: &[u16], name: &str, name_at: impl Fn(usize) -> Text) -> Option<usize> {
    let found = data::STRINGS.search(order, name, |&at| name_at(usize::from(at)));
    found.ok().map(|at| usize::from(order[at]))
}

/// The pairs of one of the keyword tables, such as [`WIDE_KEYWORDS`]: each a name and its text.
pub(crate) fn pairs(
    table: &'static [(Text, Text)],
) -> impl Iterator<Item = (&'static str, &'static str)> {
    table
        .iter()
        .map(|&(name, text)| (data::STRINGS.get(name), data::STRINGS.get(text)))
}

/// The names of one of the name tables, such as [`TAG_NAMES`].
pub(crate) fn names(table: &'static [Text]) -> impl Iterator<Item = &'static str> + Clone {
    data::STRINGS.iter(table)
}

/// The color functions: each a label, the function, the text it inserts and its documentation.
pub(crate) fn color_functions() -> impl Iterator<Item = [&'static str; 4]> {
    data::COLOR_FUNCTIONS
        .iter()
        .map(|row| row.map(|text| data::STRINGS.get(text)))
}

/// The units of the kind of value `restriction`, such as `length`.
pub(crate) fn units(restriction: &str) -> impl Iterator<Item = &'static str> {
    let units = data::UNITS
        .iter()
        .find(|&&(name, _)| data::STRINGS.get(name) == restriction);
    units
        .into_iter()
        .flat_map(|&(_, units)| data::STRINGS.iter(units))
}

pub(crate) mod vendor {
    // Printed by `oracle.ts stylesheet-data`, one row a line.
    #[rustfmt::skip]
    pub(crate) mod data;
}

#[cfg(test)]
mod tests;
