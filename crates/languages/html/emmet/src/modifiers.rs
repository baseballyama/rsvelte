//! What a node's place and class names make of it once its snippet is known: the element a bare
//! class stands for, one attribute of each name, filler text, a label's input and block names.

use crate::lorem::{Filler, Random};
use crate::settings::{Filters, Settings};
use crate::unroll::{Attribute, Delimiter, Node, Part};
use crate::vendor::data;

/// A node around the one being changed.
struct Ancestor {
    name: String,
    repetition: Option<usize>,
    /// The block its class names belong to.
    block: Option<String>,
}

struct Transform<'a> {
    settings: &'a Settings,
    filters: Filters,
    random: &'a mut Random,
    /// The nodes around the one being changed, from the outermost.
    ancestors: Vec<Ancestor>,
}

pub(crate) fn transform(
    nodes: &mut [Node],
    settings: &Settings,
    filters: Filters,
    random: &mut Random,
) {
    Transform {
        settings,
        filters,
        random,
        ancestors: Vec::new(),
    }
    .all(nodes);
}

impl Transform<'_> {
    fn all(&mut self, nodes: &mut [Node]) {
        for node in nodes {
            let block = self.node(node);
            self.ancestors.push(Ancestor {
                name: node.name.clone().unwrap_or_default(),
                repetition: node.repetition,
                block,
            });
            self.all(&mut node.children);
            self.ancestors.pop();
        }
    }

    /// Changes `node` and returns the block its class names belong to.
    fn node(&mut self, node: &mut Node) -> Option<String> {
        if node.name.is_none() && node.attributes.is_some() {
            node.name = Some(self.implicit_name().to_owned());
        }
        if let Some(attributes) = &mut node.attributes {
            merge(attributes, self.settings.output.reverse_attributes);
        }
        if let Some(filler) = node.name.as_deref().and_then(Filler::named) {
            let repetition = (node.repetition)
                .or_else(|| self.ancestors.iter().rev().find_map(|a| a.repetition));
            let first = repetition.is_none_or(|repetition| repetition == 0);
            node.value = Some(vec![Part::Text(filler.text(first, self.random))]);
            node.attributes = None;
            node.name = (node.repetition.is_some() && !self.ancestors.is_empty())
                .then(|| self.implicit_name().to_owned());
        }
        if node.name.as_deref() == Some("label") {
            label(node);
        }
        (self.filters.block_element_modifier)
            .then(|| self.class_names(node))
            .flatten()
    }

    /// The element that stands where only a class or an attribute is written.
    fn implicit_name(&self) -> &'static str {
        let parent = (self.ancestors.last()).map_or_else(String::new, |a| a.name.to_lowercase());
        match parent.as_str() {
            "p" => "span",
            "ul" | "ol" => "li",
            "table" | "tbody" | "thead" | "tfoot" => "tr",
            "tr" => "td",
            "colgroup" => "col",
            "select" | "optgroup" => "option",
            "audio" | "video" => "source",
            "object" => "param",
            "map" => "area",
            parent if data::STRINGS.contains(data::INLINE_ELEMENTS, parent) => "span",
            _ => "div",
        }
    }

    /// Completes `-element` and `_modifier` in the class names of `node` with their block's name.
    fn class_names(&self, node: &mut Node) -> Option<String> {
        let class = (node.attributes.iter_mut().flatten())
            .find(|attribute| attribute.name == "class" && attribute.value.is_some())?;
        let written = (class.value.iter().flatten()).fold(String::new(), |mut all, part| {
            all.push_str(match part {
                Part::Text(text) => text,
                Part::Field { name, .. } => name,
            });
            all
        });
        let mut names: Vec<&str> = Vec::new();
        for name in written.split_whitespace() {
            // `block__element_modifier` is the block's name too.
            let (block, rest) = match name.find('_') {
                Some(at) if at > 0 && !name.starts_with('-') => name.split_at(at),
                _ => (name, ""),
            };
            for name in std::iter::once(block).chain([rest]) {
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        let own = block_of(&names).map(str::to_owned);
        let output = &self.settings.output;
        let mut full: Vec<String> = Vec::new();
        for name in names {
            let mut base = None;
            let mut rest = name;
            if let Some((dashes, element, after)) = short(rest, '-') {
                let block = self.block(own.as_deref(), dashes);
                let element = format!("{block}{}{element}", output.element_separator);
                full.push(element.clone());
                base = Some(element);
                rest = after;
            }
            if let Some((underscores, modifier, after)) = short(rest, '_') {
                let base = base.unwrap_or_else(|| {
                    let block = self.block(own.as_deref(), underscores).to_owned();
                    full.push(block.clone());
                    block
                });
                full.push(format!("{base}{}{modifier}", output.modifier_separator));
                rest = after;
            }
            if rest.len() == name.len() {
                full.push(name.to_owned());
            }
        }
        let mut value = String::new();
        for (index, name) in full.iter().enumerate() {
            if name.is_empty() || full[..index].contains(name) {
                continue;
            }
            if !value.is_empty() {
                value.push(' ');
            }
            value.push_str(name);
        }
        if !value.is_empty() {
            class.value = Some(vec![Part::Text(value)]);
        }
        own
    }

    /// The block `depth` levels up, where 1 is the node itself, whose own block is `own`, or the
    /// closest one further up.
    fn block<'b>(&'b self, own: Option<&'b str>, depth: usize) -> &'b str {
        (self.ancestors.iter().map(|a| a.block.as_deref()))
            .chain([own])
            .rev()
            .skip((depth - 1).min(self.ancestors.len()))
            .flatten()
            .next()
            .unwrap_or_default()
    }
}

/// The marks, the name after them and the rest of a class name that starts with `mark`.
fn short(name: &str, mark: char) -> Option<(usize, &str, &str)> {
    let after = name.trim_start_matches(mark);
    let marks = name.len() - after.len();
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '-' || (mark == '_' && c == '_');
    if marks == 0 || !after.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return None;
    }
    let end = after.find(|c| !is_part(c)).unwrap_or(after.len());
    Some((marks, &after[..end], &after[end..]))
}

/// The first of `names` that can name a block, a prefixed one such as `b-page` before others.
fn block_of<'a>(names: &[&'a str]) -> Option<&'a str> {
    let full = || {
        (names.iter().copied()).take_while(|n| short(n, '-').or_else(|| short(n, '_')).is_none())
    };
    let starts_with_letter = |name: &&str| name.starts_with(|c: char| c.is_ascii_alphabetic());
    full()
        .find(|name| starts_with_letter(name) && name[1..].starts_with('-'))
        .or_else(|| full().find(starts_with_letter))
}

/// Leaves one attribute of each name, with every class name and otherwise the last value.
fn merge(attributes: &mut Vec<Attribute>, first_wins: bool) {
    let mut merged: Vec<Attribute> = Vec::new();
    for attribute in attributes.drain(..) {
        let Some(earlier) = (merged.iter_mut()).find(|earlier| earlier.name == attribute.name)
        else {
            merged.push(attribute);
            continue;
        };
        if attribute.name == "class" {
            match (&mut earlier.value, attribute.value) {
                (Some(names), Some(more)) => {
                    if !names.is_empty() {
                        append(names, Part::Text(" ".to_owned()));
                    }
                    for part in more {
                        append(names, part);
                    }
                }
                (value, more) => *value = value.take().or(more),
            }
            continue;
        }
        if !first_wins {
            earlier.value = attribute.value;
        }
        earlier.implied |= attribute.implied;
        earlier.boolean |= attribute.boolean;
        if earlier.delimiter != Delimiter::Braces {
            earlier.delimiter = attribute.delimiter;
        }
    }
    *attributes = merged;
}

fn append(parts: &mut Vec<Part>, part: Part) {
    match (parts.last_mut(), part) {
        (Some(Part::Text(text)), Part::Text(more)) => text.push_str(&more),
        (_, part) => parts.push(part),
    }
}

/// A label around an input needs no `for`, nor the input an `id`, where they are still empty.
fn label(node: &mut Node) {
    fn input(nodes: &mut [Node]) -> Option<&mut Node> {
        for node in nodes {
            if matches!(node.name.as_deref(), Some("input" | "textarea")) {
                return Some(node);
            }
            if let Some(found) = input(&mut node.children) {
                return Some(found);
            }
        }
        None
    }
    fn drop_empty(node: &mut Node, name: &str) {
        if let Some(attributes) = &mut node.attributes {
            attributes.retain(|attribute| attribute.name != name || !is_empty(attribute));
        }
    }
    let Some(found) = input(&mut node.children) else {
        return;
    };
    drop_empty(found, "id");
    drop_empty(node, "for");
}

fn is_empty(attribute: &Attribute) -> bool {
    match attribute.value.as_deref() {
        None => true,
        Some([Part::Field { name, .. }]) => name.is_empty(),
        Some(_) => false,
    }
}
