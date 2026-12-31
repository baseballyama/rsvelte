//! What an editor offers to type in a component's markup, as the official Svelte language server's
//! HTML part offers it.
//!
//! After a `<` it offers the elements and the end tag of the element it is in, after a `</` that
//! end tag, between attributes the attributes the element takes, in quotes the values the attribute
//! takes, and after an `&` the character references.

use std::collections::HashSet;
use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_svelte_syntax::syntax_tree::Component;
use sha2::{Digest, Sha256};

use crate::elements::{self, Entry};
use crate::hover::Contents;
use crate::is_javascript_space;
use crate::markup::{Element, Markup};

/// The identifier of the task that writes the completions at the places the oracle asks at.
pub const TASK: &str = "svelte.completion/default";

#[derive(Debug, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    pub kind: Kind,
    /// What an editor sorts it by, when not by its label.
    pub sort_text: Option<String>,
    /// An editor chooses it in the list.
    pub preselect: bool,
    /// What an editor matches the typed text against, when not its label.
    pub filter_text: Option<String>,
    /// Its text holds tab stops such as `$1`.
    pub snippet: bool,
    /// The text it replaces.
    pub span: Span,
    pub new_text: String,
    pub documentation: Option<Contents>,
    /// An editor asks for completions again once it is in.
    pub suggest_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Function = 3,
    Property = 10,
    Unit = 11,
    Value = 12,
    Keyword = 14,
    Snippet = 15,
    Event = 23,
}

impl Kind {
    /// The number the protocol gives it.
    #[must_use]
    pub const fn number(self) -> u8 {
        self as u8
    }
}

/// The server's placeholder for an attribute's value, which Svelte's directives replace.
const VALUE: &str = "=\"$1\"";

/// The completions at byte `offset` of `text`, whose markup `markup` reads; `markdown` when the
/// editor shows markdown.
#[must_use]
pub fn completions(markup: &Markup, text: &str, offset: u32, markdown: bool) -> Vec<Completion> {
    let mut items = Offer {
        markup,
        text,
        offset,
        markdown,
    }
    .items();
    for item in &mut items {
        directive(item);
    }
    let languages = languages(&items);
    items.extend(languages);
    items
}

struct Offer<'a> {
    markup: &'a Markup,
    text: &'a str,
    offset: u32,
    markdown: bool,
}

impl Offer<'_> {
    fn items(&self) -> Vec<Completion> {
        let offset = self.offset;
        let element = self.markup.at(offset);
        if let Some(element) = element {
            let tag = element.name.text(self.text);
            let in_start_tag = offset < element.start_tag_end
                || (element.start_tag_open && offset == element.start_tag_end);
            if in_start_tag {
                // The server leaves a component's attributes to the TypeScript part.
                if is_component(tag) {
                    return Vec::new();
                }
                return self.in_start_tag(element, tag);
            }
            // The server's scanner reads no markup in a script or a style sheet.
            let raw = tag.eq_ignore_ascii_case("script") || tag.eq_ignore_ascii_case("style");
            if raw && element.end_tag.is_none_or(|(end_tag, _)| offset <= end_tag) {
                return Vec::new();
            }
        }
        // An element's end tag, or one being typed that closes none yet.
        if let Some((end_tag, name)) = self.markup.end_tag_at(offset) {
            if offset < end_tag + 2 {
                return Vec::new();
            }
            let name_end = if offset == end_tag + 2 && name.start_offset != offset {
                offset
            } else {
                name.end_offset
            };
            return self.end_tags(end_tag + 1, false, name_end);
        }
        if element
            .and_then(|e| e.end_tag)
            .is_some_and(|(end_tag, _)| offset > end_tag)
        {
            return Vec::new();
        }
        self.references()
    }

    fn in_start_tag(&self, element: &Element, tag: &str) -> Vec<Completion> {
        let offset = self.offset;
        let name = element.name;
        if offset == element.span.start_offset + 1 {
            let mut items = Vec::new();
            if !self.text[..offset as usize].contains(['\n', '\r']) {
                items.push(Completion {
                    documentation: Some(Contents::Text("A preamble for an HTML document.".into())),
                    ..plain(
                        "!DOCTYPE",
                        Kind::Property,
                        self.span(offset, name.end_offset),
                        "!DOCTYPE html>".into(),
                    )
                });
            }
            items.extend(self.open_tags(offset, name.end_offset));
            items.extend(self.end_tags(offset, true, name.end_offset));
            return items;
        }
        if name.start_offset < offset && offset <= name.end_offset {
            return self.open_tags(name.start_offset, name.end_offset).collect();
        }
        let value_at = |inside: bool| {
            (element.attributes.iter()).find_map(|attribute| {
                let value = attribute.value?;
                let starts = if inside {
                    value.start_offset < offset
                } else {
                    value.start_offset == offset
                };
                (starts && offset <= value.end_offset).then_some((attribute, value))
            })
        };
        if let Some((attribute, value)) = value_at(true) {
            return self.values(tag, attribute.name.text(self.text), value);
        }
        // After a space the server offers attributes, before a shorthand or a spread too.
        if self.after_space() {
            return self.attribute_names(element, tag, offset, offset);
        }
        let named = (element.attributes.iter())
            .find(|a| !a.shorthand && a.name.start_offset <= offset && offset <= a.name.end_offset);
        if let Some(attribute) = named {
            let name = attribute.name;
            return self.attribute_names(element, tag, name.start_offset, name.end_offset);
        }
        if let Some((attribute, value)) = value_at(false) {
            return self.values(tag, attribute.name.text(self.text), value);
        }
        Vec::new()
    }

    fn open_tags(&self, start: u32, end: u32) -> impl Iterator<Item = Completion> {
        let span = self.span(start, end);
        let markdown = self.markdown;
        elements::elements().map(move |entry| Completion {
            documentation: documentation(entry, markdown),
            ..plain(entry.name(), Kind::Property, span, entry.name().into())
        })
    }

    /// The end tag of the innermost element still open, or every end tag where none is.
    fn end_tags(&self, after_open: u32, in_open_tag: bool, name_end: u32) -> Vec<Completion> {
        let text = self.text;
        let offset = self.offset;
        let span = self.span(after_open, name_end);
        let close = if followed_by(text, name_end, b'>') {
            ""
        } else {
            ">"
        };
        let path = self.markup.before(offset);
        // An element's own start tag does not open it yet.
        let skip = usize::from(in_open_tag);
        let open = (path.iter().rev().skip(skip))
            .find(|e| !e.closed || e.end_tag.is_some_and(|(start, _)| start > offset));
        if let Some(open) = open {
            let tag = open.name.text(text);
            let label = format!("/{tag}");
            let mut item = Completion {
                filter_text: Some(label.clone()),
                ..plain(&label, Kind::Property, span, format!("{label}{close}"))
            };
            let start_indent = line_indent(text, open.span.start_offset);
            let end_indent = line_indent(text, after_open - 1);
            // On a line of its own, the end tag goes under its start tag.
            if let (Some(start_indent), Some(end_indent)) = (start_indent, end_indent)
                && start_indent != end_indent
            {
                item.new_text = format!("{start_indent}</{tag}{close}");
                item.span = self.span(after_open - 1 - end_indent.len() as u32, offset);
                item.filter_text = Some(format!("{end_indent}</{tag}"));
            }
            return vec![item];
        }
        if in_open_tag {
            return Vec::new();
        }
        (elements::elements())
            .map(|entry| {
                let label = format!("/{}", entry.name());
                let new_text = format!("{label}{close}");
                Completion {
                    filter_text: Some(new_text.clone()),
                    documentation: documentation(entry, self.markdown),
                    ..plain(&label, Kind::Property, span, new_text)
                }
            })
            .collect()
    }

    /// The attributes `tag` takes that `element` does not have yet, where an attribute name
    /// `start..end` is typed.
    fn attribute_names(
        &self,
        element: &Element,
        tag: &str,
        start: u32,
        end: u32,
    ) -> Vec<Completion> {
        let text = self.text;
        let bytes = text.as_bytes();
        // The server reads a `<` as the end of the name.
        let mut replace_end = self.offset;
        while replace_end < end && bytes[replace_end as usize] != b'<' {
            replace_end += 1;
        }
        let span = self.span(start, replace_end);
        let value = if followed_by(text, end, b'=') {
            ""
        } else {
            VALUE
        };
        let mut seen: HashSet<&str> = (element.attributes.iter())
            .map(|attribute| attribute.name.text(text))
            .collect();
        seen.remove(&text[start as usize..end as usize]);
        let mut items = Vec::new();
        for attribute in elements::attributes(tag) {
            let name = attribute.entry.name();
            if !seen.insert(name) {
                continue;
            }
            let mut new_text = name.to_owned();
            let with_value = attribute.value_set() != Some("v") && !value.is_empty();
            if with_value {
                new_text.push_str(value);
            }
            let suggest_again = with_value && (attribute.value_set().is_some() || name == "style");
            let kind = if attribute.value_set() == Some("handler") {
                Kind::Function
            } else {
                Kind::Value
            };
            items.push(Completion {
                snippet: true,
                documentation: documentation(&attribute.entry, self.markdown),
                suggest_again,
                ..plain(name, kind, span, new_text)
            });
        }
        items.push(Completion {
            snippet: true,
            ..plain("data-", Kind::Value, span, "data-$1=\"$2\"".into())
        });
        for name in self.markup.data_attributes() {
            let name = name.text(text);
            if name != "data-" && !seen.contains(name) {
                items.push(Completion {
                    snippet: true,
                    ..plain(name, Kind::Value, span, format!("{name}=\"$1\""))
                });
            }
        }
        items
    }

    /// The values the attribute `attribute` of `tag` takes, where its value `value` is written.
    fn values(&self, tag: &str, attribute: &str, value: Span) -> Vec<Completion> {
        let text = self.text;
        let offset = self.offset;
        let quote = text.as_bytes()[value.start_offset as usize];
        let quoted = offset > value.start_offset && matches!(quote, b'"' | b'\'');
        let span = if quoted {
            let content_start = value.start_offset + 1;
            let mut content_end = value.end_offset;
            if value.end_offset > value.start_offset
                && text.as_bytes()[value.end_offset as usize - 1] == quote
            {
                content_end -= 1;
            }
            let start = (text[content_start as usize..offset as usize].char_indices())
                .rfind(|&(_, c)| is_javascript_space(c))
                .map_or(content_start, |(at, c)| {
                    content_start + (at + c.len_utf8()) as u32
                });
            let end = text[offset as usize..content_end.max(offset) as usize]
                .find(is_javascript_space)
                .map_or_else(|| content_end.max(offset), |at| offset + at as u32);
            self.span(start, end)
        } else {
            self.span(value.start_offset, value.end_offset)
        };
        let mut items: Vec<Completion> = elements::values(tag, attribute)
            .map(|entry| {
                let insert = if quoted {
                    entry.name().to_owned()
                } else {
                    format!("\"{}\"", entry.name())
                };
                Completion {
                    filter_text: Some(insert.clone()),
                    documentation: documentation(entry, self.markdown),
                    ..plain(entry.name(), Kind::Unit, span, insert)
                }
            })
            .collect();
        items.extend(self.references());
        items
    }

    /// Every character reference, after an `&` and the letters and digits typed after it.
    fn references(&self) -> Vec<Completion> {
        let bytes = self.text.as_bytes();
        let typed = bytes[..self.offset as usize]
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_alphanumeric())
            .count();
        let ampersand = self.offset as usize - typed;
        if ampersand == 0 || bytes[ampersand - 1] != b'&' {
            return Vec::new();
        }
        let span = self.span(ampersand as u32 - 1, self.offset);
        elements::entities()
            .filter(|(name, _)| name.ends_with(';'))
            .map(|(name, value)| Completion {
                documentation: Some(Contents::Text(format!(
                    "Character entity representing '{value}'"
                ))),
                ..plain(&format!("&{name}"), Kind::Keyword, span, format!("&{name}"))
            })
            .collect()
    }

    /// The server's replace range, which starts no later than where it was asked.
    fn span(&self, start: u32, end: u32) -> Span {
        Span::new(start.min(self.offset), end)
    }

    const fn after_space(&self) -> bool {
        let offset = self.offset as usize;
        offset > 0 && is_scanner_space(self.text.as_bytes()[offset - 1])
    }
}

fn plain(label: &str, kind: Kind, span: Span, new_text: String) -> Completion {
    Completion {
        label: label.to_owned(),
        kind,
        sort_text: None,
        preselect: false,
        filter_text: None,
        snippet: false,
        span,
        new_text,
        documentation: None,
        suggest_again: false,
    }
}

fn documentation(entry: &Entry, markdown: bool) -> Option<Contents> {
    let value = entry.documentation(markdown)?;
    Some(Contents::Markup { markdown, value })
}

/// Whether the server reads `tag` as a component: it starts with no lowercase letter, or names a
/// member such as `Form.Field`.
pub(crate) fn is_component(tag: &str) -> bool {
    let starts_upper = tag
        .chars()
        .next()
        .is_some_and(|first| first.to_uppercase().eq([first]));
    starts_upper || tag.contains('.')
}

/// Whether `byte` comes first at `offset` after the spaces the server's scanner skips.
fn followed_by(text: &str, offset: u32, byte: u8) -> bool {
    let rest = &text.as_bytes()[offset as usize..];
    rest.iter().find(|b| !is_scanner_space(**b)) == Some(&byte)
}

/// The spaces the HTML scanner skips between the parts of a tag.
const fn is_scanner_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')
}

/// The spaces before `offset` on its line, or `None` when anything else comes first.
fn line_indent(text: &str, offset: u32) -> Option<&str> {
    let before = &text[..offset as usize];
    let start = before.rfind(|c: char| c == '\n' || c == '\r' || !is_javascript_space(c));
    match start {
        None => Some(before),
        Some(at) if matches!(before.as_bytes()[at], b'\n' | b'\r') => Some(&before[at + 1..]),
        Some(_) => None,
    }
}

/// Svelte's form of the value of a directive or an event attribute.
fn directive(item: &mut Completion) {
    if item.label.ends_with(':') {
        item.kind = Kind::Keyword;
        item.new_text = item.new_text.replacen(VALUE, "", 1);
    }
    if item.label.starts_with("on") {
        let legacy = item.label.starts_with("on:");
        let value = if legacy { "$2={$1}" } else { "={$1}" };
        item.new_text = item.new_text.replacen(VALUE, value, 1);
        // Svelte 5 prefers `onclick` to `on:click`.
        if legacy {
            let sort = item.sort_text.take().unwrap_or_else(|| item.label.clone());
            item.sort_text = Some(format!("z{sort}"));
        }
    }
    if item.label.starts_with("bind:") {
        item.new_text = item.new_text.replacen(VALUE, "={$1}", 1);
    }
}

/// A copy of the `script`, `style` and `template` elements with each language Svelte reads in it.
fn languages(items: &[Completion]) -> Vec<Completion> {
    let mut copies = Vec::new();
    for (tag, languages) in [
        ("script", &["ts"][..]),
        ("style", &["less", "scss"]),
        ("template", &["pug"]),
    ] {
        let Some(found) =
            (items.iter()).find(|item| item.kind == Kind::Property && item.label == tag)
        else {
            continue;
        };
        for language in languages {
            copies.push(Completion {
                label: format!("{tag} (lang=\"{language}\")"),
                sort_text: found.sort_text.clone(),
                filter_text: found.filter_text.clone(),
                new_text: format!("{} lang=\"{language}\"", found.new_text),
                documentation: found.documentation.clone(),
                ..plain("", found.kind, found.span, String::new())
            });
        }
    }
    copies
}

#[derive(Debug)]
pub(crate) struct Completions;

impl Task for Completions {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        // The oracle picks the places from the compiler's tree, so it has none where that fails.
        if let Err(error) = rsvelte_svelte_syntax::fully_parsed(context) {
            out.diagnostics.push(error.clone());
            return;
        }
        match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => {
                let text = context.source_text();
                out.file("completion.txt", listed(component, text));
            }
            Err(error) => out.diagnostics.push(error.clone()),
        }
    }
}

/// The completions at the places the oracle asks at, a line each: where it was asked, how many
/// items there are, whether the list is incomplete and the sha256 of the items, as the oracle
/// writes them.
fn listed(component: &Component, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let markup = Markup::new(component, text);
    let mut out = String::new();
    for offset in crate::asked::asked(component, text) {
        let items = completions(&markup, text, offset, true);
        // Writing to a `String` cannot fail.
        _ = writeln!(
            out,
            "{} {}",
            position(&lines, offset),
            described(&lines, &items)
        );
    }
    out
}

/// The protocol's `line:character` of `offset`.
pub(crate) fn position(lines: &LineIndex, offset: u32) -> String {
    let at = lines.line_column(offset);
    format!("{}:{}", at.line - 1, at.column)
}

/// How many `items` there are, that the list is complete, and the sha256 of the items' fields.
fn described(lines: &LineIndex, items: &[Completion]) -> String {
    let mut hash = Sha256::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            hash.update("\u{2}");
        }
        let (kind, value) = match &item.documentation {
            Some(Contents::Markup {
                markdown: true,
                value,
            }) => ("markdown:", value.as_str()),
            Some(Contents::Markup {
                markdown: false,
                value,
            }) => ("plaintext:", value.as_str()),
            Some(Contents::Text(value)) => ("text:", value.as_str()),
            None => ("", ""),
        };
        let range = format!(
            "{}-{}",
            position(lines, item.span.start_offset),
            position(lines, item.span.end_offset)
        );
        let format = if item.snippet { "2" } else { "1" };
        let command = if item.suggest_again {
            "editor.action.triggerSuggest"
        } else {
            ""
        };
        let fields = [
            item.label.as_str(),
            &item.kind.number().to_string(),
            item.sort_text.as_deref().unwrap_or_default(),
            item.filter_text.as_deref().unwrap_or_default(),
            "",
            format,
            &range,
            &item.new_text,
            &format!("{kind}{value}"),
            command,
        ];
        hash.update(fields.join("\u{1}"));
    }
    let mut out = format!("{} 0 ", items.len());
    for byte in &hash.finalize()[..8] {
        _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests;
