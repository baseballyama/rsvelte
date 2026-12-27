//! The values the server completes in a declaration: the keywords its property's data and kinds of
//! value name, the units for its number, the colors of the sheet, and its custom properties.

use std::collections::HashSet;

use rsvelte_kernel::source::packed::Text;
use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_emmet::Place;

use super::super::facts::{self, Property};
use super::super::nodes::{Kind, NodeId};
use super::{Completion, Documentation, ItemKind, move_cursor_inside_parentheses};

impl<'a> Completion<'a> {
    /// The values of `declaration`'s property, or where the data does not know it, the values
    /// other declarations of it have; then the sheet's custom properties.
    pub(super) fn value(&mut self, declaration: NodeId) {
        self.out.place = self.has_word.then_some(Place::Value);
        let name = self.property_name(declaration);
        let property = facts::property(name);
        let mut existing = self.child(declaration, |k| k == Kind::Expression);
        while let Some(node) = existing.filter(|&id| !self.nodes.get(id).children.is_empty()) {
            existing = self.nodes.child_at(node, self.offset, false);
        }
        let range = self.range(existing);
        match property {
            Some(property) => {
                for restriction in property.restrictions() {
                    self.restriction(restriction, range);
                }
                self.enumerated(property, range);
                for (keyword, documentation) in facts::pairs(facts::WIDE_KEYWORDS) {
                    let item = self.push(keyword, ItemKind::Value, range, None);
                    item.documentation = Some(Documentation::Text(documentation.to_owned()));
                }
                for (function, documentation) in facts::pairs(facts::WIDE_FUNCTIONS) {
                    let insert = move_cursor_inside_parentheses(function);
                    let item = self.push(function, ItemKind::Function, range, insert);
                    item.documentation = Some(Documentation::Text(documentation.to_owned()));
                    item.snippet = true;
                    item.retrigger = function.starts_with("var");
                }
                self.units(property, existing);
            }
            None => {
                for value in self.values_of(declaration, name) {
                    self.push(&value, ItemKind::Value, range, None);
                }
            }
        }
        self.variables(range);
    }

    /// The name of `declaration`'s property, without the `_` and `+` that end it.
    fn property_name(&self, declaration: NodeId) -> &'a str {
        let property = self.child(declaration, |k| k == Kind::Property);
        let text = property
            .and_then(|id| self.span(id))
            .map_or("", |s| s.text(self.text));
        text.trim_end_matches(['_', '+'])
    }

    fn restriction(&mut self, restriction: &str, range: Span) {
        let keywords = match restriction {
            "color" => return self.colors(range),
            "position" => facts::POSITION_KEYWORDS,
            "repeat" => facts::REPEAT_STYLE_KEYWORDS,
            "line-style" => facts::LINE_STYLE_KEYWORDS,
            "line-width" => {
                for keyword in facts::names(facts::LINE_WIDTH_KEYWORDS) {
                    self.push(keyword, ItemKind::Value, range, None);
                }
                return;
            }
            "geometry-box" => facts::GEOMETRY_BOX_KEYWORDS,
            "box" => facts::BOX_KEYWORDS,
            "image" => return self.functions(facts::IMAGE_FUNCTIONS, range),
            "timing-function" => return self.functions(facts::TIMING_FUNCTIONS, range),
            "shape" => return self.functions(facts::BASIC_SHAPE_FUNCTIONS, range),
            _ => return,
        };
        for (keyword, documentation) in facts::pairs(keywords) {
            let item = self.push(keyword, ItemKind::Value, range, None);
            item.documentation = Some(Documentation::Text(documentation.to_owned()));
        }
    }

    fn functions(&mut self, functions: &'static [(Text, Text)], range: Span) {
        for (function, documentation) in facts::pairs(functions) {
            let insert = move_cursor_inside_parentheses(function);
            let item = self.push(function, ItemKind::Function, range, insert);
            item.documentation = Some(Documentation::Text(documentation.to_owned()));
        }
    }

    /// The named colors and keywords, the colors the rest of the sheet writes, and the color
    /// functions.
    fn colors(&mut self, range: Span) {
        for (color, hex) in facts::pairs(facts::COLORS) {
            let item = self.push(color, ItemKind::Color, range, None);
            item.documentation = Some(Documentation::Text(hex.to_owned()));
        }
        for (keyword, documentation) in facts::pairs(facts::COLOR_KEYWORDS) {
            let item = self.push(keyword, ItemKind::Value, range, None);
            item.documentation = Some(Documentation::Text(documentation.to_owned()));
        }
        let mut seen = HashSet::new();
        let written: Vec<&str> = (self.nodes.walk())
            .filter(|&id| match self.kind(id) {
                Kind::HexColor => true,
                Kind::Function => self.is_color_function(id),
                _ => false,
            })
            .filter_map(|id| self.span(id))
            .filter(|span| self.offset < span.start_offset || span.end_offset < self.offset)
            .map(|span| span.text(self.text))
            .filter(|color| seen.insert(*color))
            .collect();
        for color in written {
            self.push(color, ItemKind::Color, range, None);
        }
        for [label, function, insert, documentation] in facts::color_functions() {
            let item = self.push(label, ItemKind::Function, range, Some(insert.to_owned()));
            item.detail = Some(function.to_owned());
            item.documentation = Some(Documentation::Text(documentation.to_owned()));
        }
    }

    fn is_color_function(&self, function: NodeId) -> bool {
        let name = self.child(function, |k| k == Kind::Identifier);
        let name = name
            .and_then(|id| self.span(id))
            .map_or("", |s| s.text(self.text));
        let name = name.to_ascii_lowercase();
        matches!(
            name.as_str(),
            "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch"
        )
    }

    /// The values the property's data lists.
    fn enumerated(&mut self, property: &Property, range: Span) {
        for value in property.values() {
            let name = value.name();
            let insert = (name.rfind('('))
                .filter(|_| name.ends_with(')'))
                .map(|at| format!("{}$1{}", &name[..=at], &name[at + 1..]));
            let documentation = self.documentation(value);
            let item = self.push(name, ItemKind::Value, range, insert);
            item.documentation = documentation;
            item.deprecated = property.entry.deprecated;
            let vendor = if name.starts_with('-') { "x" } else { "" };
            item.sort_text = Some(format!(" {vendor}"));
        }
    }

    /// Each unit of the property's kinds of value after the number before the offset, or `0`.
    fn units(&mut self, property: &Property, existing: Option<NodeId>) {
        let word = self.word();
        let number = number_prefix(word).unwrap_or("0");
        let existing = existing.map(|id| match self.nodes.get(id).parent {
            Some(parent) if self.kind(parent) == Kind::Term => parent,
            _ => id,
        });
        let range = self.range(existing);
        for restriction in property.restrictions() {
            for unit in facts::units(restriction) {
                self.push(&format!("{number}{unit}"), ItemKind::Unit, range, None);
            }
        }
    }

    /// The values that other declarations of the property `name` hold: their names, numbers and
    /// colors, in the order of the keys of a JavaScript object.
    fn values_of(&self, declaration: NodeId, name: &str) -> Vec<String> {
        let mut values = Vec::new();
        for id in self.nodes.walk() {
            if id == declaration
                || !matches!(self.kind(id), Kind::Declaration { .. })
                || self.property_name(id) != name
            {
                continue;
            }
            let Some(value) = self.child(id, |k| k == Kind::Expression) else {
                continue;
            };
            let mut stack = vec![value];
            while let Some(node) = stack.pop() {
                let node_ref = self.nodes.get(node);
                if matches!(
                    node_ref.kind,
                    Kind::Identifier | Kind::Numeric | Kind::HexColor
                ) && let Some(span) = node_ref.span
                {
                    values.push(span.text(self.text));
                }
                stack.extend(node_ref.children.iter().rev());
            }
        }
        object_keys(values)
    }

    /// The custom properties the sheet declares, each the first time.
    pub(super) fn custom_properties(&self) -> Vec<(&'a str, String)> {
        let mut seen = HashSet::new();
        (self.nodes.walk())
            .filter(|&id| matches!(self.kind(id), Kind::Declaration { custom: true, .. }))
            .filter_map(|id| {
                let property = self.child(id, |k| k == Kind::Property)?;
                let name = self.span(property)?.text(self.text);
                let value = self
                    .child(id, |k| k == Kind::Expression)
                    .and_then(|v| self.span(v));
                let value = value.map_or_else(String::new, |v| limited(v.text(self.text)));
                seen.insert(name).then_some((name, value))
            })
            .collect()
    }

    pub(super) fn variable_kind(value: &str) -> ItemKind {
        if is_color(value) {
            ItemKind::Color
        } else {
            ItemKind::Variable
        }
    }

    /// The sheet's custom properties, each in a `var()`.
    fn variables(&mut self, range: Span) {
        for (name, value) in self.custom_properties() {
            let insert = if name.starts_with("--") {
                format!("var({name})")
            } else {
                name.to_owned()
            };
            let kind = Self::variable_kind(&value);
            let item = self.push(name, kind, range, None);
            item.edit.1 = insert;
            item.sort_text = Some("z".to_owned());
            item.documentation = Some(Documentation::Text(value));
        }
    }

    /// In `var()`: the sheet's custom properties, the global ones, then the others it reads.
    pub(super) fn var_function(&mut self) {
        let range = self.range(None);
        let read: Vec<&'a str> = (self.nodes.walk())
            .filter(|&id| self.kind(id) == Kind::Identifier)
            .filter_map(|id| self.span(id))
            .filter(|span| self.offset < span.start_offset || span.end_offset < self.offset)
            .map(|span| span.text(self.text))
            .filter(|name| name.starts_with("--"))
            .collect();
        let declared = self.custom_properties();
        for (name, value) in &declared {
            if name.starts_with("--") {
                let kind = Self::variable_kind(value);
                let item = self.push(name, kind, range, None);
                item.documentation = Some(Documentation::Text(value.clone()));
            }
        }
        let mut declared: HashSet<&str> = declared.iter().map(|(name, _)| *name).collect();
        for global in self.globals {
            if declared.insert(&global.name) {
                let item = global.item(global.name.clone(), range);
                self.out.items.push(item);
            }
        }
        for name in object_keys(read) {
            if !declared.contains(name.as_str()) {
                self.push(&name, ItemKind::Variable, range, None);
            }
        }
    }
}

/// The number that starts `word`, as `/^-?\d[\.\d+]*/` matches it.
fn number_prefix(word: &str) -> Option<&str> {
    let digits = usize::from(word.starts_with('-'));
    if !word.as_bytes().get(digits).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let length = (word.as_bytes()[digits..].iter())
        .take_while(|c| c.is_ascii_digit() || matches!(c, b'.' | b'+'))
        .count();
    Some(&word[..digits + length])
}

/// `values` without repeats, in the order a JavaScript object lists them as keys: the array
/// indices from the smallest, then the rest in the order they came.
fn object_keys(values: Vec<&str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let unique: Vec<&str> = values.into_iter().filter(|v| seen.insert(*v)).collect();
    let index = |value: &str| {
        let canonical = value == "0" || (!value.starts_with('0') && !value.is_empty());
        let number = value.parse::<u32>().ok().filter(|&n| n != u32::MAX);
        number.filter(|_| canonical && value.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut indices: Vec<(u32, &str)> = unique
        .iter()
        .filter_map(|v| Some((index(v)?, *v)))
        .collect();
    indices.sort_unstable();
    let rest = unique.iter().filter(|v| index(v).is_none());
    indices
        .iter()
        .map(|(_, v)| *v)
        .chain(rest.copied())
        .map(str::to_owned)
        .collect()
}

/// `value` cut to 140 UTF-16 units with an ellipsis, as `getLimitedString` cuts it.
fn limited(value: &str) -> String {
    if value.encode_utf16().count() < 140 {
        return value.to_owned();
    }
    let units: Vec<u16> = value.encode_utf16().take(140).collect();
    format!("{}\u{2026}", String::from_utf16_lossy(&units))
}

/// A hex color, a named color or a color keyword, in any case.
fn is_color(value: &str) -> bool {
    let hex = value.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
    });
    hex || (facts::pairs(facts::COLORS).chain(facts::pairs(facts::COLOR_KEYWORDS)))
        .any(|(name, _)| name.eq_ignore_ascii_case(value))
}
