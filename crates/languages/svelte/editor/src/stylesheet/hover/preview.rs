//! The elements a selector matches, drawn as markup, as vscode-css-languageservice's selector
//! printing draws them: each compound an element with its name, classes, ID, pseudo-classes and
//! attributes, each in the element before it, with `…` between a compound and its descendant and
//! `⋮` before a later sibling.

use rsvelte_stylesheet_syntax::syntax_tree::{
    AttributeOperator, Combinator, ComplexSelector, Matcher, Simple,
};

/// The lines that draw `selector`, in the rules whose first selectors are `parents`, the outermost
/// first.
pub(super) fn preview(
    parents: &[&ComplexSelector],
    selector: &ComplexSelector,
    text: &str,
) -> Vec<String> {
    let mut builder = Builder {
        tree: Tree {
            elements: vec![Element::default()],
        },
        element: ROOT,
        previous: Previous::None,
        text,
    };
    for parent in parents {
        builder.selector(parent);
    }
    builder.selector(selector);
    let mut lines = Vec::new();
    builder
        .tree
        .print(&builder.tree.elements[ROOT].children, 0, &mut lines);
    lines
}

/// The element that holds the drawing, which is not drawn.
const ROOT: usize = 0;

#[derive(Default, Clone)]
struct Element {
    parent: Option<usize>,
    children: Vec<usize>,
    /// Each name with its value, where the printer reads a value as JavaScript's: `None` for
    /// `undefined`.
    attributes: Option<Vec<(String, Option<String>)>>,
    /// A line of its own, such as `…`.
    label: bool,
}

struct Tree {
    elements: Vec<Element>,
}

impl Tree {
    fn element(&mut self) -> usize {
        self.elements.push(Element::default());
        self.elements.len() - 1
    }

    fn label(&mut self, text: &str) -> usize {
        let label = self.element();
        self.add_attribute(label, "name", Some(text.to_owned()));
        self.elements[label].label = true;
        label
    }

    fn add_child(&mut self, parent: usize, child: usize) {
        self.elements[child].parent = Some(parent);
        self.elements[parent].children.push(child);
    }

    /// A second value of one name joins the first after a space, as JavaScript joins strings.
    fn add_attribute(&mut self, element: usize, name: &str, value: Option<String>) {
        let attributes = self.elements[element].attributes.get_or_insert_default();
        if let Some((_, old)) = attributes.iter_mut().find(|(n, _)| n == name) {
            *old = Some(format!(
                "{} {}",
                javascript(old.as_deref()),
                javascript(value.as_deref())
            ));
        } else {
            attributes.push((name.to_owned(), value));
        }
    }

    fn append(&mut self, element: usize, text: &str) {
        if let Some((_, value)) =
            (self.elements[element].attributes.as_mut()).and_then(|a| a.last_mut())
        {
            *value = Some(format!("{}{text}", javascript(value.as_deref())));
        }
    }

    /// The outermost element above `element` that is not the root.
    fn root_of(&self, element: usize) -> usize {
        let mut current = element;
        while let Some(parent) = self.elements[current].parent.filter(|&p| p != ROOT) {
            current = parent;
        }
        current
    }

    /// A copy of `element` without its children, in a copy of each element above it.
    fn clone_with_parent(&mut self, element: usize) -> usize {
        let copy = self.element();
        for (name, value) in self.elements[element]
            .attributes
            .clone()
            .into_iter()
            .flatten()
        {
            self.add_attribute(copy, &name, value);
        }
        if let Some(parent) = self.elements[element].parent.filter(|&p| p != ROOT) {
            let parent = self.clone_with_parent(parent);
            self.add_child(parent, copy);
        }
        copy
    }

    fn print(&self, elements: &[usize], indent: usize, out: &mut Vec<String>) {
        for &element in elements {
            out.push(format!("{}{}", "  ".repeat(indent), self.line(element)));
            self.print(&self.elements[element].children, indent + 1, out);
        }
    }

    fn line(&self, element: usize) -> String {
        let element = &self.elements[element];
        let attributes = element.attributes.as_deref().unwrap_or_default();
        let name = attributes
            .iter()
            .find(|(n, _)| n == "name")
            .map(|(_, v)| v.as_deref());
        if element.label || name == Some(Some("\u{2026}")) {
            return javascript(name.flatten()).to_owned();
        }
        let mut line = String::from("<");
        line.push_str(
            name.flatten()
                .filter(|name| !name.is_empty())
                .unwrap_or("element"),
        );
        for (name, value) in attributes.iter().filter(|(n, _)| n != "name") {
            line.push(' ');
            line.push_str(name);
            if let Some(value) = value.as_deref().filter(|v| !v.is_empty()) {
                line.push_str("=\"");
                line.push_str(unquoted(value));
                line.push('"');
            }
        }
        line.push('>');
        line
    }
}

/// Whether the server's parser reads `simple` only at the start of a compound.
const fn is_name(simple: &Simple) -> bool {
    matches!(
        simple,
        Simple::Type(_) | Simple::NamespacedType { .. } | Simple::Universal(_) | Simple::Nesting(_)
    )
}

/// How JavaScript writes a value in a string.
fn javascript(value: Option<&str>) -> &str {
    value.unwrap_or("undefined")
}

/// What the compound before the next one was.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Previous {
    None,
    Compound,
    Combinator(Combinator),
}

struct Builder<'t> {
    tree: Tree,
    /// Where the next compound's element goes.
    element: usize,
    previous: Previous,
    text: &'t str,
}

impl Builder<'_> {
    fn selector(&mut self, selector: &ComplexSelector) {
        let mut parent = None;
        // A compound that starts with `&` draws the rule's selector there, rather than above.
        let nests =
            (selector.parts.iter()).any(|part| matches!(part.simple.first(), Simple::Nesting(_)));
        if self.element != ROOT && nests {
            let outermost = self.tree.root_of(self.element);
            if self.tree.elements[outermost].parent == Some(ROOT) {
                parent = Some(self.element);
                self.element = ROOT;
                self.tree.elements[ROOT]
                    .children
                    .retain(|&child| child != outermost);
                self.previous = Previous::None;
            }
        }
        for part in &selector.parts {
            match part.combinator {
                // The server's parser reads no column combinator.
                None | Some(Combinator::Descendant | Combinator::Column) => {}
                Some(combinator) => self.previous = Previous::Combinator(combinator),
            }
            // The server's parser starts a compound at each element name and `&`, as in `&div`.
            let simple: Vec<&Simple> = part.simple.iter().collect();
            let names = simple
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, s)| is_name(s));
            let starts = std::iter::once(0).chain(names.map(|(at, _)| at));
            let ends = starts.clone().skip(1).chain(std::iter::once(simple.len()));
            for (start, end) in starts.zip(ends) {
                self.place(&simple[start..end], parent);
            }
        }
    }

    /// Draws a compound where the combinator before it puts it.
    fn place(&mut self, compound: &[&Simple], parent: Option<usize>) {
        let sibling = |c| self.previous == Previous::Combinator(c);
        if self.previous == Previous::Compound {
            let label = self.tree.label("\u{2026}");
            self.tree.add_child(self.element, label);
            self.element = label;
        } else if (sibling(Combinator::NextSibling) || sibling(Combinator::SubsequentSibling))
            && let Some(above) = self.tree.elements[self.element].parent
        {
            self.element = above;
        }
        if sibling(Combinator::SubsequentSibling) {
            let label = self.tree.label("\u{22ee}");
            self.tree.add_child(self.element, label);
        }
        let element = self.compound(compound.iter().copied(), parent);
        let outermost = self.tree.root_of(element);
        self.tree.add_child(self.element, outermost);
        self.element = element;
        self.previous = Previous::Compound;
    }

    /// The element a compound draws, in a copy of `parent` where it starts with `&`.
    fn compound<'s>(
        &mut self,
        simple: impl Iterator<Item = &'s Simple>,
        parent: Option<usize>,
    ) -> usize {
        let text = self.text;
        let mut element = self.tree.element();
        for simple in simple {
            match *simple {
                Simple::Nesting(_) => {
                    if let Some(parent) = parent {
                        element = self.tree.clone_with_parent(parent);
                        self.tree.append(element, "");
                    }
                }
                Simple::Type(span) | Simple::NamespacedType { span, .. } => {
                    let name = unescape(span.text(text));
                    self.tree.add_attribute(element, "name", Some(name));
                }
                Simple::Universal(_) => {
                    self.tree
                        .add_attribute(element, "name", Some("element".to_owned()));
                }
                Simple::Class { name, .. } => {
                    self.tree
                        .add_attribute(element, "class", Some(unescape(name.text(text))));
                }
                Simple::Identifier { name, .. } => {
                    self.tree
                        .add_attribute(element, "id", Some(unescape(name.text(text))));
                }
                Simple::PseudoClass { span, .. } | Simple::PseudoElement { span, .. } => {
                    self.tree.add_attribute(
                        element,
                        &unescape(span.text(text)),
                        Some(String::new()),
                    );
                }
                Simple::Attribute { name, matcher, .. } => {
                    let value = matcher.map(|matcher| attribute_value(matcher, text));
                    self.tree
                        .add_attribute(element, &unescape(name.text(text)), value);
                }
                Simple::Nth(_) => {}
            }
        }
        element
    }
}

/// What an attribute selector's value draws: a string as it is spelled, any other value with its
/// escapes read, with `…` for the text the operator leaves open.
fn attribute_value(matcher: Matcher, text: &str) -> String {
    let value = matcher.value.text(text);
    let value = if matcher.quoted {
        unquoted(&format!("\"{value}\"")).to_owned()
    } else {
        unquoted(&unescape(value)).to_owned()
    };
    match matcher.operator {
        AttributeOperator::Dash => format!("{value}-\u{2026}"),
        AttributeOperator::Prefix => format!("{value}\u{2026}"),
        AttributeOperator::Suffix => format!("\u{2026}{value}"),
        AttributeOperator::Includes => format!(" \u{2026} {value} \u{2026} "),
        AttributeOperator::Substring => format!("\u{2026}{value}\u{2026}"),
        AttributeOperator::Equal => value,
    }
}

/// `value` without a quote at each end, where no line ends between them.
fn unquoted(value: &str) -> &str {
    let inner = value
        .strip_prefix(['"', '\''])
        .and_then(|rest| rest.strip_suffix(['"', '\'']));
    inner
        .filter(|inner| !inner.contains(['\n', '\r', '\u{2028}', '\u{2029}']))
        .unwrap_or(value)
}

/// The text the language service's scanner reads as an unquoted string at the start of `content`,
/// with its escapes read; `content` itself where it reads none.
fn unescape(content: &str) -> String {
    let mut out = String::new();
    let mut read = false;
    let mut chars = content.chars().peekable();
    loop {
        match chars.peek().copied() {
            Some('\\') => {
                chars.next();
                let mut digits = String::new();
                while digits.len() < 6 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                    digits.extend(chars.next());
                }
                if digits.is_empty() {
                    match chars.next() {
                        Some('\n' | '\r' | '\u{c}') => break,
                        // At the end, the scanner reads the code 0 it peeks there.
                        next => out.push(next.unwrap_or('\0')),
                    }
                } else {
                    let code = u32::from_str_radix(&digits, 16).unwrap_or_default();
                    // JavaScript keeps the low 16 bits, which may be half a surrogate pair.
                    if code != 0 {
                        out.push(char::from_u32(code & 0xFFFF).unwrap_or('\u{fffd}'));
                    }
                    match chars.peek() {
                        Some(' ' | '\t' | '\n' | '\u{c}') => _ = chars.next(),
                        Some('\r') => {
                            chars.next();
                            chars.next_if_eq(&'\n');
                        }
                        _ => {}
                    }
                }
                read = true;
            }
            Some(c)
                if !matches!(
                    c,
                    '\0' | '\'' | '"' | '(' | ')' | ' ' | '\t' | '\n' | '\u{c}' | '\r'
                ) =>
            {
                chars.next();
                out.push(c);
                read = true;
            }
            _ => break,
        }
    }
    if read { out } else { content.to_owned() }
}

#[cfg(test)]
mod tests;
