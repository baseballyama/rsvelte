//! The custom properties that other style sheets declare for each component.

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_emmet::settings::Language;

use super::{Completion, Documentation, Item, read};
use crate::stylesheet::Source;

/// A custom property that a style sheet outside the component declares for each component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Global {
    pub name: String,
    pub value: String,
    /// The file that declares it, as an editor shows it.
    pub file: String,
}

/// The custom properties the style sheet `text` in `language` declares, each the first time, with
/// their values.
#[must_use]
pub fn custom_properties(text: &str, language: Language) -> Vec<(String, String)> {
    let content = Span::new(0, text.len() as u32);
    let Some(nodes) = read(Source { content, language }, text) else {
        return Vec::new();
    };
    (Completion::new(&nodes, text, 0, 0, false).custom_properties())
        .into_iter()
        .filter(|(name, _)| name.starts_with("--"))
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

impl Global {
    /// The completion that writes `label` in place of `range`.
    pub(super) fn item(&self, label: String, range: Span) -> Item {
        let Self { name, value, file } = self;
        Item {
            kind: Completion::variable_kind(value),
            sort_text: None,
            edit: (range, label.clone()),
            label,
            snippet: false,
            documentation: Some(Documentation::Text(format!("{name}: {value}"))),
            retrigger: false,
            detail: Some(file.clone()),
            deprecated: false,
        }
    }
}
