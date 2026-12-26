//! What an editor completes in a component's style sheet, as the official Svelte language server's
//! CSS part completes it.
//!
//! The server walks from the node at the offset to the root and asks each node for completions
//! until one gives some or starts before the offset: a property's name gives the properties, a
//! selector the pseudo-classes, pseudo-elements, tags and classes, a value the values its property
//! takes, and the sheet the at-rules and the selectors.

use std::collections::HashSet;
use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_syntax::StyleSheet;
use sha2::{Digest, Sha256};

use super::facts::{self, Entry};
use super::nodes::{Kind, NodeId, Nodes, ROOT};

mod values;

/// The identifier of the task that writes the completions at the places the oracle asks at.
pub const TASK: &str = "svelte.css-completion/default";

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

/// The completions at byte `offset` of `text`, in the style sheet `sheet`; `None` outside it.
/// `markdown` when the editor shows markdown.
#[must_use]
pub fn completions(
    sheet: &StyleSheet,
    text: &str,
    offset: u32,
    markdown: bool,
) -> Option<Vec<Item>> {
    let content = sheet.content;
    if offset < content.start_offset || offset > content.end_offset {
        return None;
    }
    let nodes = Nodes::new(sheet, text);
    Some(Completion::new(&nodes, text, content.start_offset, offset, markdown).run())
}

/// The characters before which `getCurrentWord` stops.
const WORD_ENDS: &[u8] = b" \t\n\r\":{[()]},*>+";

struct Completion<'a> {
    nodes: &'a Nodes,
    text: &'a str,
    offset: u32,
    path: Vec<NodeId>,
    /// Where the word before the offset starts, which the server's selectors move before a `:`.
    word_start: u32,
    markdown: bool,
    items: Vec<Item>,
}

impl<'a> Completion<'a> {
    fn new(nodes: &'a Nodes, text: &'a str, start: u32, offset: u32, markdown: bool) -> Self {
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
            markdown,
            items: Vec::new(),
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

    fn run(mut self) -> Vec<Item> {
        for index in (0..self.path.len()).rev() {
            let node = self.path[index];
            let handled = match self.kind(node) {
                Kind::Property => {
                    let declaration = self.parent(node);
                    self.property_proposals(declaration);
                    true
                }
                Kind::Expression => {
                    self.expression(node);
                    true
                }
                Kind::SimpleSelector => {
                    if let Some(rule) = self.nodes.ancestor(node, |k| k == Kind::RuleSet) {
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
                Kind::SupportsCondition | Kind::Uri => true,
                Kind::Stylesheet => {
                    self.top_level();
                    true
                }
                _ => false,
            };
            if handled
                && (!self.items.is_empty() || i64::from(self.offset) > self.nodes.start(node))
            {
                return self.items;
            }
        }
        match self.nodes.first_child_before(ROOT, self.offset) {
            None => self.top_level(),
            Some(node) if self.kind(node) == Kind::RuleSet => self.rule_set(node),
            Some(node) if self.kind(node) == Kind::Supports => self.supports(node),
            Some(_) => {}
        }
        self.items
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
        self.items.push(Item {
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
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    /// Every property, to replace the name of `declaration` or to start one.
    fn property_proposals(&mut self, declaration: Option<NodeId>) {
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

#[derive(Debug)]
pub(crate) struct StylesheetCompletions;

impl Task for StylesheetCompletions {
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
        let component = match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        match super::of(component, text) {
            Ok(sheet) => {
                let listed = sheet.map_or_else(String::new, |sheet| listed(sheet, text));
                out.file("completion.txt", listed);
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// The completions at each place the oracle asks at, a line each: where it was asked, how many
/// items, `0` for a complete list, and the sha256 of the items as the oracle writes them.
fn listed(sheet: &StyleSheet, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let nodes = Nodes::new(sheet, text);
    let mut out = String::new();
    for offset in super::places::places(sheet, text, true) {
        let items = Completion::new(&nodes, text, sheet.content.start_offset, offset, true).run();
        let fields: Vec<String> = (items.iter())
            .map(|item| {
                let (range, new_text) = &item.edit;
                let documentation = match &item.documentation {
                    Some(Documentation::Markup { markdown, value }) => {
                        let kind = if *markdown { "markdown" } else { "plaintext" };
                        format!("{kind}:{value}")
                    }
                    Some(Documentation::Text(value)) => format!("text:{value}"),
                    None => String::new(),
                };
                [
                    item.label.clone(),
                    item.kind.number().to_string(),
                    item.sort_text.clone().unwrap_or_default(),
                    String::new(),
                    String::new(),
                    if item.snippet { "2" } else { "" }.to_owned(),
                    format!("{}-{}", at(range.start_offset), at(range.end_offset)),
                    new_text.clone(),
                    documentation,
                    if item.retrigger {
                        "editor.action.triggerSuggest"
                    } else {
                        ""
                    }
                    .to_owned(),
                    item.detail.clone().unwrap_or_default(),
                    if item.deprecated { "1" } else { "" }.to_owned(),
                ]
                .join("\u{1}")
            })
            .collect();
        // Writing to a `String` cannot fail.
        _ = write!(out, "{} {} 0 ", at(offset), items.len());
        for byte in &Sha256::digest(fields.join("\u{2}").as_bytes())[..8] {
            _ = write!(out, "{byte:02x}");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
