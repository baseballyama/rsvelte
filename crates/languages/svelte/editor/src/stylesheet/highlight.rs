//! What an editor highlights in a component's style sheet when the cursor is on a part of it, as
//! the official Svelte language server's CSS part highlights it.
//!
//! The server finds the symbol the node at the cursor names: a custom property, a keyframes name
//! or a rule's selector, looked up through the scopes that blocks make. It highlights each node
//! that names the same symbol, or without one, each node of the same type and text.

use std::fmt::Write as _;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::language_service::tree::NodeType;

use super::nodes::{Kind, NodeId, Nodes, ROOT};

/// The identifier of the task that writes the highlights at the places the oracle asks at.
pub const TASK: &str = "svelte.css-highlight/default";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub span: Span,
    /// Where the symbol is declared, rather than read.
    pub write: bool,
}

/// The highlights at byte `offset` of `text`, in the style sheet `sheet`; `None` outside it.
#[must_use]
pub fn highlights(sheet: &StyleSheet, text: &str, offset: u32) -> Option<Vec<Highlight>> {
    let content = sheet.content;
    if offset < content.start_offset || offset > content.end_offset {
        return None;
    }
    let nodes = Nodes::new(sheet, text);
    Some(Symbols::new(&nodes, text).highlights(offset))
}

/// What a name refers to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reference {
    Rule,
    Keyframe,
    Variable,
    Function,
    /// The name of a `@property`, which no symbol is of.
    Property,
}

struct Symbol<'a> {
    name: &'a str,
    reference: Reference,
}

/// The range a block's symbols are seen in.
struct Scope<'a> {
    start: i64,
    length: i64,
    parent: Option<usize>,
    children: Vec<usize>,
    symbols: Vec<Symbol<'a>>,
}

struct Symbols<'a> {
    nodes: &'a Nodes,
    text: &'a str,
    /// The global scope first.
    scopes: Vec<Scope<'a>>,
}

impl<'a> Symbols<'a> {
    fn new(nodes: &'a Nodes, text: &'a str) -> Self {
        let global = Scope {
            start: 0,
            length: i64::MAX,
            parent: None,
            children: Vec::new(),
            symbols: Vec::new(),
        };
        let mut symbols = Self {
            nodes,
            text,
            scopes: vec![global],
        };
        for id in nodes.walk() {
            symbols.visit(id);
        }
        symbols
    }

    fn text(&self, id: NodeId) -> Option<&'a str> {
        self.nodes.get(id).span.map(|span| span.text(self.text))
    }

    fn range(&self, id: NodeId) -> (i64, i64) {
        let start = self.nodes.start(id);
        (start, self.nodes.end(id) - start)
    }

    fn visit(&mut self, id: NodeId) {
        let node = self.nodes.get(id);
        match node.kind {
            Kind::Keyframe => {
                let name = (node.children.iter())
                    .find(|&&child| self.nodes.get(child).kind == Kind::Identifier)
                    .and_then(|&child| self.text(child))
                    .unwrap_or("");
                self.add(id, name, Reference::Keyframe);
            }
            Kind::Declaration { custom: true, .. } => {
                let property = node.children.first().copied();
                if let Some(name) = property.and_then(|property| self.text(property)) {
                    let name = name.trim_end_matches(['_', '+']);
                    self.scopes[0].symbols.push(Symbol {
                        name,
                        reference: Reference::Variable,
                    });
                }
            }
            Kind::RuleSet => {
                let (start, length) = self.range(id);
                let Some(scope) = self.find_scope(0, start, length) else {
                    return;
                };
                let list = node.children.first().copied();
                let selectors = list.map_or(&[][..], |list| &*self.nodes.get(list).children);
                for &selector in selectors {
                    let selector = self.nodes.get(selector);
                    // Only a selector of one compound can be extended.
                    if let (Kind::Selector, [compound]) = (selector.kind, &*selector.children)
                        && let Some(name) = self.text(*compound)
                    {
                        self.scopes[scope].symbols.push(Symbol {
                            name,
                            reference: Reference::Rule,
                        });
                    }
                }
            }
            Kind::Declarations => {
                let (start, length) = self.range(id);
                if start != -1
                    && let Some(scope) = self.find_scope(0, start, length)
                {
                    let current = &self.scopes[scope];
                    if current.start != start || current.length != length {
                        let child = self.scopes.len();
                        self.scopes.push(Scope {
                            start,
                            length,
                            parent: Some(scope),
                            children: Vec::new(),
                            symbols: Vec::new(),
                        });
                        self.scopes[scope].children.push(child);
                    }
                }
            }
            _ => {}
        }
    }

    /// Adds a symbol of `reference` to the scope that holds node `id`.
    fn add(&mut self, id: NodeId, name: &'a str, reference: Reference) {
        let (start, length) = self.range(id);
        if start == -1 {
            return;
        }
        if let Some(scope) = self.find_scope(0, start, length) {
            self.scopes[scope].symbols.push(Symbol { name, reference });
        }
    }

    fn find_scope(&self, scope: usize, start: i64, length: i64) -> Option<usize> {
        let current = &self.scopes[scope];
        let holds =
            current.start <= start && current.start.saturating_add(current.length) > start + length;
        (holds || (current.start == start && current.length == length))
            .then(|| self.find_in_scope(scope, start, length))
    }

    fn find_in_scope(&self, scope: usize, start: i64, length: i64) -> usize {
        let end = start + length;
        let children = &self.scopes[scope].children;
        let after = children.partition_point(|&child| self.scopes[child].start <= end);
        let Some(&last) = after.checked_sub(1).and_then(|at| children.get(at)) else {
            return scope;
        };
        let child = &self.scopes[last];
        if child.start <= start && child.start + child.length >= start + length {
            return self.find_in_scope(last, start, length);
        }
        scope
    }

    /// The kinds of symbol node `id` can name.
    fn references(&self, id: NodeId) -> Option<&'static [Reference]> {
        let node = self.nodes.get(id);
        if node.kind == Kind::Identifier {
            let parent = node.parent.map(|parent| self.nodes.get(parent));
            match parent.map(|parent| parent.kind) {
                Some(Kind::Keyframe) => return Some(&[Reference::Keyframe]),
                Some(Kind::Function) => return Some(&[Reference::Function]),
                Some(Kind::AtRule(NodeType::PropertyAtRule)) => {
                    return Some(&[Reference::Property]);
                }
                _ => {}
            }
            if self.text(id).is_some_and(|name| name.starts_with("--")) {
                return Some(&[Reference::Variable]);
            }
            if self.names_keyframes(id) {
                return Some(&[Reference::Keyframe]);
            }
        }
        self.nodes
            .ancestor(id, |kind| kind == Kind::Selector)
            .map(|_| &[Reference::Rule][..])
    }

    /// Whether identifier `id` starts the value of an `animation` or `animation-name`.
    fn names_keyframes(&self, id: NodeId) -> bool {
        let Some(declaration) = self.nodes.ancestor(id, |kind| {
            matches!(kind, Kind::Declaration { custom: false, .. })
        }) else {
            return false;
        };
        let children = &self.nodes.get(declaration).children;
        let value =
            (children.iter()).find(|&&child| self.nodes.get(child).kind == Kind::Expression);
        let (Some(&value), Some(span)) = (value, self.nodes.get(id).span) else {
            return false;
        };
        let Some(value) = self.nodes.get(value).span else {
            return false;
        };
        let encloses =
            value.start_offset <= span.start_offset && span.end_offset <= value.end_offset;
        let property = children.first().and_then(|&property| self.text(property));
        let property = property.map_or("", |name| name.trim_end_matches(['_', '+']));
        // A vendor prefix such as `-webkit-` does not change the property.
        let property = match property
            .strip_prefix('-')
            .and_then(|rest| rest.split_once('-'))
        {
            Some((_, unprefixed)) => unprefixed,
            None => property,
        };
        encloses
            && value.start_offset == span.start_offset
            && matches!(property, "animation" | "animation-name")
    }

    /// The symbol node `id` names: its scope and its place in it.
    fn find_symbol(&self, id: NodeId, references: &[Reference]) -> Option<(usize, usize)> {
        let name = self.text(id)?;
        let (start, length) = self.range(id);
        let mut scope = self.find_scope(0, start, length);
        while let Some(at) = scope {
            for &reference in references {
                let found = (self.scopes[at].symbols.iter())
                    .position(|symbol| symbol.name == name && symbol.reference == reference);
                if let Some(index) = found {
                    return Some((at, index));
                }
            }
            scope = self.scopes[at].parent;
        }
        None
    }

    fn highlights(&self, offset: u32) -> Vec<Highlight> {
        let Some(mut target) = self.nodes.at(offset) else {
            return Vec::new();
        };
        let node = self.nodes.get(target);
        if matches!(node.kind, Kind::Stylesheet | Kind::Declarations) {
            return Vec::new();
        }
        if let Some(parent) = node.parent
            && node.kind == Kind::Identifier
            && self.nodes.get(parent).kind == Kind::Class
        {
            target = parent;
        }
        let symbol =
            (self.references(target)).and_then(|references| self.find_symbol(target, references));
        let Some(name) = self.text(target) else {
            return Vec::new();
        };
        let kind = self.nodes.get(target).kind;
        let mut found = Vec::new();
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            let candidate = self.nodes.get(id);
            let named = self.text(id) == Some(name);
            if let Some(symbol) = symbol {
                if named && self.names(id, symbol) {
                    found.push(self.highlight(id));
                    continue;
                }
            } else if named && same_type(kind, candidate.kind) {
                found.push(self.highlight(id));
            }
            stack.extend(candidate.children.iter().rev());
        }
        found
    }

    /// Whether node `id` names the symbol at `symbol`.
    fn names(&self, id: NodeId, (scope, index): (usize, usize)) -> bool {
        let reference = self.scopes[scope].symbols[index].reference;
        (self.references(id))
            .filter(|references| references.contains(&reference))
            .and_then(|references| self.find_symbol(id, references))
            == Some((scope, index))
    }

    fn highlight(&self, id: NodeId) -> Highlight {
        let node = self.nodes.get(id);
        let parent = node.parent.map(|parent| self.nodes.get(parent).kind);
        let declares_variable = node.kind == Kind::Identifier
            && parent == Some(Kind::Property)
            && self.text(id).is_some_and(|name| name.starts_with("--"));
        Highlight {
            span: node.span.unwrap_or_default(),
            write: node.kind == Kind::Selector
                || declares_variable
                || parent == Some(Kind::Keyframe),
        }
    }
}

/// Whether the server's parser gives nodes of `a` and `b` the same type.
fn same_type(a: Kind, b: Kind) -> bool {
    match (a, b) {
        (Kind::Declaration { custom: a, .. }, Kind::Declaration { custom: b, .. }) => a == b,
        (Kind::List | Kind::Node, Kind::List | Kind::Node) => true,
        _ => a == b,
    }
}

pub(crate) struct StylesheetHighlights;

impl Task for StylesheetHighlights {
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
                out.file("highlight.txt", listed);
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// The highlights at each place the oracle asks at, a line each: where it was asked, then each
/// highlight's range and kind.
fn listed(sheet: &StyleSheet, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let nodes = Nodes::new(sheet, text);
    let symbols = Symbols::new(&nodes, text);
    let mut out = String::new();
    for offset in super::places::places(sheet, text, true) {
        out.push_str(&at(offset));
        for found in symbols.highlights(offset) {
            let kind = if found.write { 3 } else { 2 };
            let (start, end) = (at(found.span.start_offset), at(found.span.end_offset));
            _ = write!(out, " {start}-{end} {kind}");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
