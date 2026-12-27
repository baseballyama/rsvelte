//! What an editor completes in a component's style sheet, as the official Svelte language server's
//! CSS part completes it.
//!
//! The server walks from the node at the offset to the root and asks each node for completions
//! until one gives some or starts before the offset: a property's name gives the properties, a
//! selector the pseudo-classes, pseudo-elements, tags and classes, a value the values its property
//! takes, and the sheet the at-rules and the selectors.

use std::collections::HashSet;

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_emmet::Place;
use rsvelte_stylesheet_emmet::settings::Language;
use rsvelte_stylesheet_syntax::language_service;
use rsvelte_stylesheet_syntax::language_service::scanner::Dialect;
use rsvelte_stylesheet_syntax::language_service::tree::NodeType;

use super::Source;
use super::facts::{self, Entry};
use super::nodes::{Kind, NodeId, Nodes, ROOT};

mod globals;
pub(crate) mod task;
mod values;

pub use globals::{Global, custom_properties};

#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub kind: ItemKind,
    pub sort_text: Option<String>,
    /// The text it replaces, and the text that replaces it.
    pub edit: (Span, String),
    /// The new text is a snippet with `$1`-style places.
    pub snippet: bool,
    pub documentation: Option<Documentation>,
    /// The editor completes again after it, as after a property's name.
    pub retrigger: bool,
    pub detail: Option<String>,
    /// Nonstandard or obsolete, which an editor strikes through.
    pub deprecated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Function,
    Variable,
    Property,
    Unit,
    Value,
    Keyword,
    Color,
}

impl ItemKind {
    /// The kind's number in the language server protocol.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::Function => 3,
            Self::Variable => 6,
            Self::Property => 10,
            Self::Unit => 11,
            Self::Value => 12,
            Self::Keyword => 14,
            Self::Color => 16,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Documentation {
    /// From the CSS data, in markdown where the editor shows it.
    Markup { markdown: bool, value: String },
    /// A sentence or a value, as the language service's own lists give.
    Text(String),
}

/// What to complete at a place in a style sheet.
#[derive(Debug, Default)]
pub struct Completions {
    /// Nothing in SCSS and Less, whose own functions and variables this does not know.
    pub items: Vec<Item>,
    /// What the word being typed there starts, which may be an abbreviation.
    pub place: Option<Place>,
}

/// The completions at byte `offset` of `text`, in the style sheet `source`; `None` outside it.
/// `markdown` when the editor shows markdown. `globals` complete where a value does.
///
/// The sheet is read past its errors, as a property being typed is one.
#[must_use]
pub fn completions(
    source: Source,
    text: &str,
    offset: u32,
    markdown: bool,
    globals: &[Global],
) -> Option<Completions> {
    let content = source.content;
    if offset < content.start_offset || offset > content.end_offset {
        return None;
    }
    // The server has no parser for Sass with indentation, and takes an abbreviation at any place.
    let Some(nodes) = read(source, text) else {
        return Some(Completions {
            items: Vec::new(),
            place: Some(Place::Property),
        });
    };
    let completion = Completion {
        globals,
        ..Completion::new(&nodes, text, content.start_offset, offset, markdown)
    };
    let range = completion.range(None);
    let mut completions = completion.run();
    // As the server finds a value's place, which it has in SCSS and Less too.
    let takes_value = (completions.items.iter()).any(|item| item.kind == ItemKind::Value);
    if source.language != Language::Standard {
        completions.items.clear();
    }
    if takes_value {
        let values = globals.iter().map(|global| Item {
            // After the values of the property itself.
            sort_text: Some("z".to_owned()),
            ..global.item(format!("var({})", global.name), range)
        });
        completions.items.extend(values);
    }
    Some(completions)
}

/// The tree of the style sheet `source`; `None` for a language without braces.
pub(super) fn read(source: Source, text: &str) -> Option<Nodes> {
    let dialect = match source.language {
        Language::Standard => Dialect::Standard,
        Language::Scss => Dialect::Scss,
        Language::Less => Dialect::Less,
        Language::Indented => return None,
    };
    let tree = language_service::parse(text, source.content, dialect);
    Some(Nodes::from_tree(&tree))
}

/// The characters before which `getCurrentWord` stops.
const WORD_ENDS: &[u8] = b" \t\n\r\":{[()]},*>+";

pub(super) struct Completion<'a> {
    nodes: &'a Nodes,
    text: &'a str,
    offset: u32,
    path: Vec<NodeId>,
    /// Where the word before the offset starts, which the server's selectors move before a `:`.
    word_start: u32,
    has_word: bool,
    markdown: bool,
    globals: &'a [Global],
    out: Completions,
}

impl<'a> Completion<'a> {
    pub(super) fn new(
        nodes: &'a Nodes,
        text: &'a str,
        start: u32,
        offset: u32,
        markdown: bool,
    ) -> Self {
        let before = &text.as_bytes()[start as usize..offset as usize];
        let word = before
            .iter()
            .rev()
            .take_while(|c| !WORD_ENDS.contains(c))
            .count();
        Self {
            nodes,
            text,
            offset,
            path: nodes.path(offset),
            word_start: offset - word as u32,
            has_word: word > 0,
            markdown,
            globals: &[],
            out: Completions::default(),
        }
    }

    fn word(&self) -> &'a str {
        &self.text[self.word_start as usize..self.offset as usize]
    }

    fn kind(&self, id: NodeId) -> Kind {
        self.nodes.get(id).kind
    }

    fn span(&self, id: NodeId) -> Option<Span> {
        self.nodes.get(id).span
    }

    /// The parent of `id`, past a list, as `getParent` finds it.
    fn parent(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes.get(id).parent?;
        if self.kind(parent) == Kind::List {
            return self.nodes.get(parent).parent;
        }
        Some(parent)
    }

    fn child(&self, id: NodeId, kind: impl Fn(Kind) -> bool) -> Option<NodeId> {
        (self.nodes.get(id).children.iter())
            .copied()
            .find(|&child| kind(self.kind(child)))
    }

    pub(super) fn run(mut self) -> Completions {
        for index in (0..self.path.len()).rev() {
            let node = self.path[index];
            let handled = match self.kind(node) {
                Kind::Property => {
                    let declaration = self.parent(node);
                    self.property_proposals(declaration);
                    true
                }
                Kind::Expression => {
                    let parent = self.nodes.get(node).parent;
                    if parent.is_none_or(|p| self.kind(p) != Kind::Other(NodeType::Interpolation)) {
                        self.expression(node);
                    }
                    true
                }
                Kind::SimpleSelector => {
                    let owner =
                        |k| matches!(k, Kind::RuleSet | Kind::Other(NodeType::ExtendsReference));
                    if let Some(rule) = (self.nodes.ancestor(node, owner))
                        .filter(|&owner| self.kind(owner) == Kind::RuleSet)
                    {
                        let nested = self.is_nested(rule);
                        self.selectors(Some(rule), nested);
                    }
                    true
                }
                Kind::FunctionArgument => {
                    if let Some(function) = self.parent(node) {
                        self.function_argument(Some(node), function);
                    }
                    true
                }
                Kind::Declarations => {
                    self.declarations(node);
                    true
                }
                Kind::RuleSet => {
                    self.rule_set(node);
                    true
                }
                Kind::Function => {
                    self.function_argument(None, node);
                    true
                }
                Kind::Supports => {
                    self.supports(node);
                    true
                }
                Kind::SupportsCondition
                | Kind::Uri
                | Kind::VariableDeclaration { .. }
                | Kind::Other(
                    NodeType::Interpolation
                    | NodeType::FunctionDeclaration
                    | NodeType::MixinReference
                    | NodeType::ExtendsReference,
                ) => true,
                Kind::Stylesheet => {
                    self.top_level();
                    true
                }
                _ => false,
            };
            if handled
                && (!self.out.items.is_empty() || i64::from(self.offset) > self.nodes.start(node))
            {
                return self.out;
            }
        }
        match self.nodes.first_child_before(ROOT, self.offset) {
            None => self.top_level(),
            Some(node) if self.kind(node) == Kind::RuleSet => self.rule_set(node),
            Some(node) if self.kind(node) == Kind::Supports => self.supports(node),
            Some(_) => {}
        }
        self.out
    }

    /// A rule in a block of declarations, as in another rule or an at-rule.
    fn is_nested(&self, rule: NodeId) -> bool {
        let parent = self.nodes.get(rule).parent;
        parent.is_some_and(|p| {
            self.nodes
                .ancestor(p, |k| k == Kind::Declarations)
                .is_some()
        })
    }

    /// The text `existing` covers where it holds the offset on one line, or else the word before
    /// the offset, as `getCompletionRange` gives it.
    fn range(&self, existing: Option<NodeId>) -> Span {
        if let Some(span) = existing.and_then(|id| self.span(id))
            && span.start_offset <= self.offset
            && self.offset <= span.end_offset
            && !span.text(self.text).contains(['\n', '\r'])
        {
            return span;
        }
        Span::new(self.word_start, self.offset)
    }

    fn documentation(&self, entry: &Entry) -> Option<Documentation> {
        let value = entry.documentation(self.markdown)?;
        Some(Documentation::Markup {
            markdown: self.markdown,
            value,
        })
    }

    fn push(
        &mut self,
        label: &str,
        kind: ItemKind,
        range: Span,
        insert: Option<String>,
    ) -> &mut Item {
        let snippet = insert.is_some();
        self.out.items.push(Item {
            label: label.to_owned(),
            kind,
            sort_text: None,
            edit: (range, insert.unwrap_or_else(|| label.to_owned())),
            snippet,
            documentation: None,
            retrigger: false,
            detail: None,
            deprecated: false,
        });
        let last = self.out.items.len() - 1;
        &mut self.out.items[last]
    }

    /// Every property, to replace the name of `declaration` or to start one.
    fn property_proposals(&mut self, declaration: Option<NodeId>) {
        self.out.place = self.has_word.then_some(Place::Property);
        let (range, colon, semicolon) = match declaration {
            Some(declaration) => {
                let property = self.child(declaration, |k| k == Kind::Property);
                let Kind::Declaration {
                    colon, semicolon, ..
                } = self.kind(declaration)
                else {
                    return;
                };
                (self.range(property), colon.is_some(), semicolon.is_some())
            }
            None => (self.range(None), false, true),
        };
        let end_snippet = !colon || (!semicolon && self.offset >= range.end_offset);
        for property in facts::properties() {
            let entry = &property.entry;
            let name = entry.name();
            let mut insert = name.to_owned();
            if !colon {
                insert.push_str(": ");
            }
            if end_snippet {
                insert.push_str("$0;");
            }
            let documentation = self.documentation(entry);
            let prefix = if name.starts_with('-') { 'x' } else { 'd' };
            let item = self.push(name, ItemKind::Property, range, Some(insert));
            item.documentation = documentation;
            item.deprecated = entry.deprecated;
            item.retrigger = !colon;
            item.sort_text = Some(format!("{prefix}_{:x}", 255 - property.relevance));
        }
    }

    fn expression(&mut self, expression: NodeId) {
        if let Some(parent) = self.parent(expression)
            && self.kind(parent) == Kind::FunctionArgument
        {
            if let Some(function) = self.parent(parent) {
                self.function_argument(Some(parent), function);
            }
            return;
        }
        let declaration = self.nodes.ancestor(expression, |k| {
            matches!(k, Kind::Declaration { custom: false, .. })
        });
        let Some(declaration) = declaration else {
            return;
        };
        match self.nodes.child_at(expression, self.offset, true) {
            Some(node) if !matches!(self.kind(node), Kind::Numeric | Kind::Identifier) => {}
            _ => self.value(declaration),
        }
    }

    fn function_argument(&mut self, argument: Option<NodeId>, function: NodeId) {
        let identifier = self.child(function, |k| k == Kind::Identifier);
        if identifier
            .and_then(|id| self.span(id))
            .is_none_or(|s| s.text(self.text) != "var")
        {
            return;
        }
        let arguments = self.child(function, |k| k == Kind::List);
        let first = arguments.and_then(|list| self.nodes.get(list).children.first().copied());
        if first.is_none() || first == argument {
            self.var_function();
        }
    }

    fn declarations(&mut self, declarations: NodeId) {
        if i64::from(self.offset) == self.nodes.start(declarations) {
            return;
        }
        let Some(node) = self.nodes.first_child_before(declarations, self.offset) else {
            return self.property_proposals(None);
        };
        match self.kind(node) {
            Kind::Declaration {
                colon, semicolon, ..
            } => {
                if colon.is_none_or(|colon| self.offset <= colon) {
                    self.property_proposals(Some(node));
                } else if let Some(semicolon) = semicolon.filter(|&s| s < self.offset) {
                    if self.offset != semicolon + 1 {
                        self.property_proposals(None);
                    }
                } else {
                    self.value(node);
                }
            }
            Kind::VariableDeclaration { colon, semicolon } => {
                let is_in_name = colon.is_none_or(|colon| self.offset <= colon);
                if is_in_name || semicolon.is_some_and(|semicolon| semicolon + 1 < self.offset) {
                    self.property_proposals(None);
                }
            }
            _ if self.word().starts_with('@') => self.property_proposals(None),
            Kind::RuleSet => self.property_proposals(None),
            _ => {}
        }
    }

    fn rule_set(&mut self, rule: NodeId) {
        let declarations = self.child(rule, |k| k == Kind::Declarations);
        let block = declarations.and_then(|id| self.span(id));
        if let Some(block) = block
            && block.text(self.text).ends_with('}')
            && self.offset >= block.end_offset
        {
            return self.top_level();
        }
        match (declarations, block) {
            (Some(declarations), Some(block)) if self.offset > block.start_offset => {
                self.declarations(declarations);
            }
            _ => {
                let nested = self.is_nested(rule);
                self.selectors(Some(rule), nested);
            }
        }
    }

    fn supports(&mut self, supports: NodeId) {
        let block = self.child(supports, |k| k == Kind::Declarations);
        let in_condition = block
            .and_then(|id| self.span(id))
            .is_none_or(|block| self.offset <= block.start_offset);
        if !in_condition {
            self.top_level();
        }
    }

    /// The at-rules and the selectors, as at the root of the sheet.
    fn top_level(&mut self) {
        let range = self.range(None);
        for entry in facts::at_rules() {
            let documentation = self.documentation(entry);
            let item = self.push(entry.name(), ItemKind::Keyword, range, None);
            item.documentation = documentation;
            item.deprecated = entry.deprecated;
        }
        self.selectors(None, false);
    }

    /// The pseudo-classes and pseudo-elements, the tags at the root, the classes of the sheet, and
    /// in a nested rule's first selector the properties.
    fn selectors(&mut self, rule: Option<NodeId>, nested: bool) {
        let existing = (self.path.iter().rev().copied()).find(|&id| {
            matches!(
                self.kind(id),
                Kind::Pseudo | Kind::Id | Kind::Class | Kind::ElementName
            )
        });
        let bytes = self.text.as_bytes();
        let colon_before = |start: u32| start > 0 && bytes[start as usize - 1] == b':';
        if existing.is_none() && colon_before(self.word_start) {
            self.word_start -= 1;
            if colon_before(self.word_start) {
                self.word_start -= 1;
            }
        }
        let range = self.range(existing);
        for (entries, vendor) in [
            (facts::pseudo_classes(), ":-"),
            (facts::pseudo_elements(), "::-"),
        ] {
            for entry in entries {
                let name = entry.name();
                let insert = move_cursor_inside_parentheses(name);
                let documentation = self.documentation(entry);
                let item = self.push(name, ItemKind::Function, range, insert);
                item.documentation = documentation;
                item.deprecated = entry.deprecated;
                if name.starts_with(vendor) {
                    item.sort_text = Some("x".to_owned());
                }
            }
        }
        if !nested {
            for tag in facts::names(facts::TAG_NAMES).chain(facts::names(facts::SVG_ELEMENTS)) {
                self.push(tag, ItemKind::Keyword, range, None);
            }
        }
        let mut visited: HashSet<&str> = HashSet::from([self.word()]);
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            let node = self.nodes.get(id);
            if node.kind != Kind::SimpleSelector {
                stack.extend(node.children.iter().rev());
                continue;
            }
            let Some(span) = node.span.filter(|s| !s.is_empty()) else {
                continue;
            };
            let selector = span.text(self.text);
            if selector.starts_with('.') && visited.insert(selector) {
                self.push(selector, ItemKind::Keyword, range, None);
            }
        }
        if let Some(rule) = rule.filter(|_| nested) {
            let list = self.child(rule, |k| k == Kind::List);
            let first = list.and_then(|list| self.nodes.get(list).children.first().copied());
            let before = list.and_then(|list| self.nodes.first_child_before(list, self.offset));
            if before.is_some() && before == first {
                self.property_proposals(None);
            }
        }
    }
}

/// `name` with the cursor between its `()`, as a snippet; `None` when it has no `()` at its end.
fn move_cursor_inside_parentheses(name: &str) -> Option<String> {
    name.strip_suffix("()").map(|name| format!("{name}($1)"))
}

#[cfg(test)]
mod tests;
