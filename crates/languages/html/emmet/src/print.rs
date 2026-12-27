//! Writes an abbreviation's nodes as markup, with the tab stops numbered through.

use crate::settings::{Filters, Output, Quotes, Settings, VoidEnd};
use crate::unroll::{Attribute, Delimiter, Node, Part, field};
use crate::vendor::data;

struct Printer<'a> {
    output: &'a Output,
    comment: bool,
    out: String,
    level: usize,
    /// The number of the next tab stop.
    field: u32,
}

/// Where the cursor goes in an element or an attribute without content.
const CURSOR: Part = Part::Field {
    index: 0,
    name: String::new(),
};

pub(crate) fn printed(nodes: &[Node], settings: &Settings, filters: Filters) -> String {
    let mut printer = Printer {
        output: &settings.output,
        comment: filters.comment,
        out: String::new(),
        level: 0,
        field: 1,
    };
    printer.all(nodes, None);
    printer.out
}

impl Printer<'_> {
    fn all(&mut self, nodes: &[Node], parent: Option<&Node>) {
        for index in 0..nodes.len() {
            self.node(nodes, index, parent);
        }
    }

    fn node(&mut self, siblings: &[Node], index: usize, parent: Option<&Node>) {
        let node = &siblings[index];
        let on_own_line = self.on_own_line(siblings, index, parent);
        let indented = parent.is_some_and(|parent| {
            let named = |name: &String| self.output.unindented.contains(name);
            !parent.is_text() && !parent.name.as_ref().is_some_and(named)
        });
        self.level += usize::from(indented);
        if on_own_line {
            self.newline(self.level);
        }
        if let Some(name) = &node.name {
            self.element(node, name);
        } else if !self.around_children(node)
            && let Some(value) = &node.value
        {
            self.parts(value);
            self.all(&node.children, Some(node));
        }
        if on_own_line
            && index == siblings.len() - 1
            && let Some(parent) = parent
        {
            let outer = usize::from(!parent.is_text());
            self.newline(self.level.saturating_sub(outer));
        }
        self.level -= usize::from(indented);
    }

    fn element(&mut self, node: &Node, name: &str) {
        let tag = self.output.tag_case.apply(name);
        let commented = self.comment
            && (node.attributes.iter().flatten())
                .any(|attribute| self.output.commented.contains(&attribute.name));
        if commented {
            self.template(&self.output.comment_before, node);
        }
        self.out.push('<');
        self.text(&tag);
        for attribute in node.attributes.iter().flatten() {
            let left_out = attribute.implied
                && attribute.delimiter == Delimiter::None
                && attribute.value.as_ref().is_none_or(Vec::is_empty);
            if !left_out && !attribute.name.is_empty() {
                self.attribute(attribute);
            }
        }
        if node.self_closing && node.children.is_empty() && node.value.is_none() {
            self.out.push_str(match self.output.void_end {
                VoidEnd::Plain => ">",
                VoidEnd::SpacedSlash => " />",
                VoidEnd::Slash => "/>",
            });
            return;
        }
        self.out.push('>');
        if !self.around_children(node) {
            if let Some(value) = &node.value {
                let block = value.iter().any(has_newline) || starts_with_block(value);
                self.content(value, block);
            }
            self.all(&node.children, Some(node));
            if node.value.is_none() && node.children.is_empty() {
                let open = self.output.always_open.iter().any(|open| open == name);
                self.content(&[CURSOR], open);
            }
        }
        self.out.push_str("</");
        self.text(&tag);
        self.out.push('>');
        if commented {
            self.template(&self.output.comment_after, node);
        }
    }

    /// Writes `value`, on lines of its own where `block`.
    fn content(&mut self, value: &[Part], block: bool) {
        if block {
            self.level += 1;
            self.newline(self.level);
        }
        self.parts(value);
        if block {
            self.level -= 1;
            self.newline(self.level);
        }
    }

    fn attribute(&mut self, attribute: &Attribute) {
        let name = self.output.attribute_case.apply(&attribute.name);
        self.out.push(' ');
        self.text(&name);
        let (open, close) = match attribute.delimiter {
            Delimiter::Braces => ('{', '}'),
            _ => match self.output.quotes {
                Quotes::Double => ('"', '"'),
                Quotes::Single => ('\'', '\''),
            },
        };
        let boolean = attribute.boolean
            || data::STRINGS.contains(data::BOOLEAN_ATTRIBUTES, &attribute.name.to_lowercase());
        if attribute.value.is_none() && boolean && self.output.compact_booleans {
            if self.output.void_end != VoidEnd::Plain {
                self.out.extend(['=', open, close]);
            }
            return;
        }
        self.out.extend(['=', open]);
        match &attribute.value {
            Some(value) => self.parts(value),
            None if boolean => self.text(&name),
            None => self.parts(&[CURSOR]),
        }
        self.out.push(close);
    }

    /// Writes the children of `node` in place of the first tab stop of its text, if it has one.
    fn around_children(&mut self, node: &Node) -> bool {
        let Some(value) = &node.value else {
            return false;
        };
        let Some(at) = value.iter().position(Part::is_field) else {
            return false;
        };
        if node.children.is_empty() {
            return false;
        }
        self.parts(&value[..at]);
        let before = self.out.len();
        self.all(&node.children, Some(node));
        let mut rest = &value[at + 1..];
        // After children on lines of their own the text goes on without its leading space.
        if self.out[before..].contains('\n')
            && let [Part::Text(text), after @ ..] = rest
        {
            self.text(text.trim_start());
            rest = after;
        }
        self.parts(rest);
        true
    }

    /// Writes a comment's template, in which `[.CLASS]` stands for the class name with what is
    /// beside the attribute's name, and for nothing where `node` has none.
    fn template(&mut self, template: &str, node: &Node) {
        let mut rest = template;
        while let Some(open) = rest.find('[') {
            let Some((before, name, after, end)) = placeholder(&rest[open + 1..]) else {
                break;
            };
            self.text(&rest[..open]);
            let value = (node.attributes.iter().flatten().rev())
                .find(|attribute| attribute.name.to_uppercase() == name)
                .and_then(|attribute| attribute.value.as_deref());
            if let Some(value) = value {
                self.text(before);
                self.parts(value);
                self.text(after);
            }
            rest = &rest[open + 1 + end..];
        }
        self.text(rest);
    }

    fn parts(&mut self, parts: &[Part]) {
        let mut largest = None;
        for part in parts {
            match part {
                Part::Text(text) => self.text(text),
                Part::Field { index, name } => {
                    let number = self.field.saturating_add(*index);
                    self.out.push_str(&field(number, name));
                    largest = largest.max(Some(*index));
                }
            }
        }
        if let Some(largest) = largest {
            self.field = self.field.saturating_add(largest).saturating_add(1);
        }
    }

    /// Writes `text`, each line of it indented.
    fn text(&mut self, text: &str) {
        let mut rest = text;
        while let Some(end) = rest.find(['\r', '\n']) {
            self.out.push_str(&rest[..end]);
            self.newline(self.level);
            let length = if rest[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
            rest = &rest[end + length..];
        }
        self.out.push_str(rest);
    }

    fn newline(&mut self, indent: usize) {
        self.out.push('\n');
        self.out.extend(std::iter::repeat_n('\t', indent));
    }

    /// Whether the node `index` of `siblings` goes on a line of its own in `parent`.
    fn on_own_line(&self, siblings: &[Node], index: usize, parent: Option<&Node>) -> bool {
        let node = &siblings[index];
        if !self.output.format || (index == 0 && parent.is_none()) {
            return false;
        }
        if parent.is_some_and(Node::is_text) && siblings.len() == 1 {
            return false;
        }
        let before = &siblings[..index];
        let after = &siblings[index + 1..];
        if node.is_text() {
            let value = node.value.as_deref().unwrap_or_default();
            if before.last().is_some_and(Node::is_text)
                || after.first().is_some_and(Node::is_text)
                || value.iter().any(has_newline)
                || (value.iter().any(Part::is_field) && !node.children.is_empty())
            {
                return true;
            }
        }
        if !is_inline(node) {
            return true;
        }
        match before.last() {
            // The first inline node goes on its own line where a block follows it.
            None if !after.iter().all(is_inline) => return true,
            Some(previous) if !is_inline(previous) => return true,
            _ => {}
        }
        let most = self.output.inline_break;
        if most > 0 {
            let beside = before
                .iter()
                .rev()
                .take_while(|node| is_inline(node))
                .count()
                + after.iter().take_while(|node| is_inline(node)).count();
            if beside + 1 >= most {
                return true;
            }
        }
        (0..node.children.len()).any(|index| self.on_own_line(&node.children, index, parent))
    }
}

/// Whether `node` is an inline element or a text.
fn is_inline(node: &Node) -> bool {
    let is_text = || node.value.is_some() && node.attributes.is_none();
    (node.name.as_deref()).map_or_else(is_text, is_inline_name)
}

fn is_inline_name(name: &str) -> bool {
    data::STRINGS.contains(data::INLINE_ELEMENTS, &name.to_lowercase())
}

fn has_newline(part: &Part) -> bool {
    matches!(part, Part::Text(text) if text.contains(['\r', '\n']))
}

/// Whether `value` starts with the tag of an element that is not inline.
fn starts_with_block(value: &[Part]) -> bool {
    let Some(Part::Text(text)) = value.first() else {
        return false;
    };
    let Some(tag) = text.strip_prefix('<') else {
        return false;
    };
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':');
    let end = tag.find(|c| !is_name(c)).unwrap_or(tag.len());
    end > 0
        && tag[end..].starts_with(|c: char| c == '>' || c.is_whitespace())
        && !is_inline_name(&tag[..end])
}

/// What is before, in and after the name of the placeholder that starts `text`, and where it ends.
fn placeholder(text: &str) -> Option<(&str, &str, &str, usize)> {
    let bytes = text.as_bytes();
    let mut name = 0..0;
    let mut open = 1_usize;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'A'..=b'Z' => {
                let is_name = |b: &u8| {
                    b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
                };
                let length = bytes[at..].iter().take_while(|b| is_name(b)).count();
                name = at..at + length;
                at += length;
                continue;
            }
            b'[' => open += 1,
            b']' => {
                open -= 1;
                if open == 0 {
                    let (before, after) = (&text[..name.start], &text[name.end..at]);
                    return Some((before, &text[name], after, at + 1));
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}
