//! The properties and at-rules the official Svelte language server's CSS part describes, with the
//! documentation it shows for each, and the pseudo-elements it knows.

use std::fmt::Write as _;

use vendor::data;

/// A property or an at-rule, as the CSS data describes it.
#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) name: &'static str,
    /// The warning before the description of a nonstandard or obsolete entry.
    warning: Option<u16>,
    description: u16,
    /// The browsers' support, shown without a warning: one of [`data::BASELINE_IMAGES`] and its
    /// words.
    baseline: Option<(u8, u16)>,
    syntax: Option<u16>,
    references: &'static [(&'static str, &'static str)],
}

impl Entry {
    /// The documentation the language service writes: the warning and the description, then the
    /// browsers' support, the syntax and the references, apart by blank lines.
    pub(crate) fn documentation(&self, markdown: bool) -> String {
        let text = |index: u16| data::TEXTS[usize::from(index)];
        let mut out = String::new();
        if let Some(warning) = self.warning {
            out.push_str(text(warning));
        }
        push_escaped(&mut out, text(self.description), markdown);
        if let Some((image, words)) = self.baseline {
            out.push_str("\n\n");
            if markdown {
                out.push_str(data::BASELINE_IMAGES[usize::from(image)]);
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
        if !self.references.is_empty() {
            out.push_str("\n\n");
            for (index, (name, url)) in self.references.iter().enumerate() {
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
        out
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

/// The described property named `name`, in its case.
pub(crate) fn property(name: &str) -> Option<&'static Entry> {
    find(data::PROPERTIES, name)
}

/// The described at-rule named `name`, its `@` included.
pub(crate) fn at_rule(name: &str) -> Option<&'static Entry> {
    find(data::AT_RULES, name)
}

/// Whether the data knows the pseudo-element `name`, its `::` included.
pub(crate) fn is_pseudo_element(name: &str) -> bool {
    data::PSEUDO_ELEMENTS.binary_search(&name).is_ok()
}

fn find(entries: &'static [Entry], name: &str) -> Option<&'static Entry> {
    let found = entries.binary_search_by(|entry| entry.name.cmp(name));
    found.ok().map(|at| &entries[at])
}

mod vendor {
    // Printed by `oracle.ts stylesheet-data`, one row a line.
    #[rustfmt::skip]
    pub(super) mod data;
}

#[cfg(test)]
mod tests;
