//! A component's style sheet as the official Svelte language server's CSS parser builds it: the
//! nodes of `vscode-css-languageservice`, each with its span, parent and children, which its
//! editor features walk.
//!
//! The nodes come from the compiler's tree; only the values of declarations are read again, by
//! the language service's scanner.

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::language_service::{self, Kind as Token, Token as Scanned};
use rsvelte_stylesheet_syntax::syntax_tree::{
    Combinator, ComplexSelector, Declaration, Rule, RuleKind, Simple,
};

use super::reading::{AtRule, Body, at_rule, is_keyframes};

mod expression;
mod media;
mod supports;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NodeId(u32);

#[derive(Debug)]
pub(crate) struct Node {
    pub(crate) kind: Kind,
    /// `None` for a list with nothing in it, which the parser places nowhere.
    pub(crate) span: Option<Span>,
    pub(crate) parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Stylesheet,
    RuleSet,
    /// The selectors of a rule, or the arguments of a function.
    List,
    Selector,
    /// A compound selector.
    SimpleSelector,
    ElementName,
    /// `svg|` before an element name.
    NamespacePrefix,
    Class,
    Id,
    Attribute,
    Pseudo,
    /// A combinator or `&`.
    Combinator,
    Declarations,
    Declaration {
        colon: u32,
        semicolon: Option<u32>,
        custom: bool,
    },
    Property,
    Identifier,
    Expression,
    BinaryExpression,
    Term,
    Operator,
    Numeric,
    HexColor,
    StringLiteral,
    Uri,
    Function,
    FunctionArgument,
    Prio,
    Media,
    MediaQuery,
    MediaCondition,
    MediaFeature,
    /// A ratio such as `16/9` in a media feature.
    RatioValue,
    Supports,
    SupportsCondition,
    Keyframe,
    KeyframeSelector,
    UnknownAtRule,
    /// An at-rule the server reads, with what it reads of it.
    AtRule,
    /// Any other node, such as a unary operator or a value in parentheses.
    Node,
}

#[derive(Debug)]
pub(crate) struct Nodes {
    nodes: Vec<Node>,
}

pub(crate) const ROOT: NodeId = NodeId(0);

impl Nodes {
    pub(crate) fn new(sheet: &StyleSheet, text: &str) -> Self {
        let mut nodes = Self { nodes: Vec::new() };
        // The parser's sheet runs from its first token to its last, rules or not.
        let tokens = language_service::tokens(text, sheet.content);
        let span = match (tokens.first(), tokens.last()) {
            (Some(first), Some(last)) => first.span.to(last.span),
            _ => sheet.content,
        };
        let root = nodes.alloc(Kind::Stylesheet, Some(span));
        let mut builder = Builder {
            nodes: &mut nodes,
            sheet,
            text,
        };
        builder.items(
            root,
            &[],
            &sheet.rules,
            Body::Statements,
            sheet.content.end_offset,
        );
        nodes
    }

    pub(crate) fn get(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    fn alloc(&mut self, kind: Kind, span: Option<Span>) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind,
            span,
            parent: None,
            children: Vec::new(),
        });
        id
    }

    fn attach(&mut self, parent: NodeId, child: NodeId) {
        self.nodes[child.0 as usize].parent = Some(parent);
        self.nodes[parent.0 as usize].children.push(child);
    }

    fn add(&mut self, parent: NodeId, kind: Kind, span: Option<Span>) -> NodeId {
        let id = self.alloc(kind, span);
        self.attach(parent, id);
        id
    }

    /// Where `id` starts, or -1 for a list the parser places nowhere.
    pub(crate) fn start(&self, id: NodeId) -> i64 {
        self.get(id).span.map_or(-1, |s| i64::from(s.start_offset))
    }

    /// Where `id` ends, or -2 for a list the parser places nowhere.
    pub(crate) fn end(&self, id: NodeId) -> i64 {
        self.get(id).span.map_or(-2, |s| i64::from(s.end_offset))
    }

    /// The shortest node whose span holds `offset`, the later of two as long, as
    /// `getNodeAtOffset` finds it.
    pub(crate) fn at(&self, offset: u32) -> Option<NodeId> {
        let holds = |id: NodeId| {
            self.get(id)
                .span
                .is_some_and(|s| s.start_offset <= offset && offset <= s.end_offset)
        };
        let mut found: Option<NodeId> = None;
        let mut stack = vec![ROOT];
        while let Some(id) = stack.pop() {
            let node = self.get(id);
            if node.span.is_some() {
                if !holds(id) {
                    continue;
                }
                let length = |id: NodeId| self.get(id).span.map_or(0, Span::len);
                if found.is_none_or(|best| length(id) <= length(best)) {
                    found = Some(id);
                }
            }
            stack.extend(node.children.iter().rev());
        }
        found
    }

    /// The nodes from the root to the node at `offset`, as `getNodePath` lists them.
    pub(crate) fn path(&self, offset: u32) -> Vec<NodeId> {
        let mut path: Vec<NodeId> =
            std::iter::successors(self.at(offset), |&id| self.get(id).parent).collect();
        path.reverse();
        path
    }

    /// The last child of `id` that starts at or before `offset`.
    pub(crate) fn first_child_before(&self, id: NodeId, offset: u32) -> Option<NodeId> {
        (self.get(id).children.iter().rev())
            .copied()
            .find(|&child| self.start(child) <= i64::from(offset))
    }

    /// The child of `id` that holds `offset`, or with `deep` the innermost such descendant.
    pub(crate) fn child_at(&self, id: NodeId, offset: u32, deep: bool) -> Option<NodeId> {
        let child = self
            .first_child_before(id, offset)
            .filter(|&child| self.end(child) >= i64::from(offset))?;
        if deep {
            return Some(self.child_at(child, offset, true).unwrap_or(child));
        }
        Some(child)
    }

    /// The nearest of `id` and its ancestors that is a `kind`.
    pub(crate) fn ancestor(&self, id: NodeId, kind: impl Fn(Kind) -> bool) -> Option<NodeId> {
        std::iter::successors(Some(id), |&id| self.get(id).parent)
            .find(|&id| kind(self.get(id).kind))
    }

    /// Every node, each before its children, in document order.
    pub(crate) fn walk(&self) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = vec![ROOT];
        std::iter::from_fn(move || {
            let id = stack.pop()?;
            stack.extend(self.get(id).children.iter().rev());
            Some(id)
        })
    }
}

struct Builder<'a> {
    nodes: &'a mut Nodes,
    sheet: &'a StyleSheet,
    text: &'a str,
}

/// What a block holds, in document order.
enum Item<'s> {
    Declaration(&'s Declaration),
    Rule(&'s Rule),
}

impl Builder<'_> {
    /// The declarations and rules of a block the parser reads as `body`, which ends at `end`.
    fn items(
        &mut self,
        parent: NodeId,
        declarations: &[Declaration],
        rules: &[Rule],
        body: Body,
        end: u32,
    ) {
        let mut items: Vec<(u32, Item<'_>)> = (declarations.iter())
            .map(|d| (d.span.start_offset, Item::Declaration(d)))
            .chain(rules.iter().map(|r| (r.span.start_offset, Item::Rule(r))))
            .collect();
        items.sort_by_key(|(start, _)| *start);
        for (index, (_, item)) in items.iter().enumerate() {
            let next = items.get(index + 1).map_or(end, |(start, _)| *start);
            match item {
                // Where only rules are read, a declaration is no node the editor's features use.
                Item::Declaration(_) if body == Body::Statements => {}
                Item::Declaration(declaration) => self.declaration(parent, declaration, next),
                Item::Rule(rule) => self.rule(parent, rule, body),
            }
        }
    }

    fn block(&mut self, parent: NodeId, rule: &Rule, block: Span, body: Body) {
        let declarations = self.nodes.add(parent, Kind::Declarations, Some(block));
        let end = block.end_offset.saturating_sub(1);
        self.items(declarations, &rule.declarations, &rule.children, body, end);
    }

    fn rule(&mut self, parent: NodeId, rule: &Rule, body: Body) {
        match &rule.kind {
            RuleKind::Style { selectors, block } => {
                let (Some(first), Some(last)) = (selectors.first(), selectors.last()) else {
                    return;
                };
                let span = Span::new(first.span.start_offset, block.end_offset);
                let set = self.nodes.add(parent, Kind::RuleSet, Some(span));
                let covered = Span::new(first.span.start_offset, last.span.end_offset);
                let selector_list = self.nodes.add(set, Kind::List, Some(covered));
                for selector in selectors {
                    self.selector(selector_list, selector);
                }
                self.block(set, rule, *block, Body::Declarations);
            }
            RuleKind::Keyframe { prelude, block } => {
                let span = Span::new(prelude.start_offset, block.end_offset);
                let selector = self.nodes.add(parent, Kind::KeyframeSelector, Some(span));
                self.block(selector, rule, *block, Body::Declarations);
            }
            RuleKind::At {
                name,
                prelude,
                block,
                ..
            } => self.at_rule(parent, rule, *name, *prelude, *block, body),
        }
    }

    fn at_rule(
        &mut self,
        parent: NodeId,
        rule: &Rule,
        name: Span,
        prelude: Span,
        block: Option<Span>,
        body: Body,
    ) {
        let start = rule.span.start_offset;
        let name_text = name.text(self.text);
        let without_block = || {
            let end = if prelude.is_empty() {
                name.end_offset
            } else {
                super::without_trailing_comments(prelude, self.sheet).end_offset
            };
            // The parser reads these three to their `;`.
            let to_semicolon = ["charset", "namespace", "layer"]
                .iter()
                .any(|own| name_text.eq_ignore_ascii_case(own));
            let semicolon =
                (language_service::tokens(self.text, Span::new(end, rule.span.end_offset)))
                    .first()
                    .filter(|token| to_semicolon && token.kind == Token::Semicolon)
                    .map(|token| token.span.end_offset);
            Span::new(start, semicolon.unwrap_or(end))
        };
        match at_rule(name_text, body) {
            AtRule::Unknown => {
                // The parser skips the rest without a node, so the at-rule ends at its name.
                let span = Span::new(start, name.end_offset);
                let node = self.nodes.add(parent, Kind::UnknownAtRule, Some(span));
                self.nodes.add(node, Kind::Node, Some(span));
            }
            AtRule::Opaque => {
                let node = self.nodes.add(parent, Kind::AtRule, Some(without_block()));
                if name_text.eq_ignore_ascii_case("namespace") {
                    let tokens = language_service::tokens(self.text, prelude);
                    if let Some(first) = tokens.first().filter(|token| token.kind == Token::Ident) {
                        self.nodes.add(node, Kind::Identifier, Some(first.span));
                    }
                }
            }
            AtRule::Block { body, media } => {
                let keyframes = is_keyframes(name_text);
                let kind = match () {
                    () if media => Kind::Media,
                    () if keyframes => Kind::Keyframe,
                    () if name_text.eq_ignore_ascii_case("supports") => Kind::Supports,
                    () => Kind::AtRule,
                };
                let span = block.map_or_else(without_block, |b| Span::new(start, b.end_offset));
                let node = self.nodes.add(parent, kind, Some(span));
                if keyframes {
                    self.nodes
                        .add(node, Kind::Node, Some(Span::new(start, name.end_offset)));
                }
                if !prelude.is_empty() {
                    let prelude = super::without_trailing_comments(prelude, self.sheet);
                    if kind == Kind::Supports {
                        let tokens = language_service::tokens(self.text, prelude);
                        supports::condition(self.nodes, node, &tokens, self.text);
                    } else if name_text.eq_ignore_ascii_case("container") {
                        let tokens = language_service::tokens(self.text, prelude);
                        media::containers(self.nodes, node, &tokens, self.text);
                    } else if kind == Kind::Media && name_text.eq_ignore_ascii_case("media") {
                        let list = self.nodes.add(node, Kind::Node, Some(prelude));
                        let tokens = language_service::tokens(self.text, prelude);
                        media::queries(self.nodes, list, &tokens, self.text);
                    } else {
                        let kind = if kind == Kind::Keyframe {
                            Kind::Identifier
                        } else {
                            Kind::Node
                        };
                        self.nodes.add(node, kind, Some(prelude));
                    }
                }
                if let Some(block) = block {
                    self.block(node, rule, block, body);
                }
            }
        }
    }

    fn selector(&mut self, parent: NodeId, selector: &ComplexSelector) {
        let node = self.nodes.add(parent, Kind::Selector, Some(selector.span));
        for part in &selector.parts {
            match part.combinator {
                Some(Combinator::Descendant) | None => {}
                Some(combinator) => {
                    let length = if combinator == Combinator::Column {
                        2
                    } else {
                        1
                    };
                    let start = part.span.start_offset;
                    let span = Span::new(start, start + length);
                    self.nodes.add(node, Kind::Combinator, Some(span));
                }
            }
            let first = part.simple.first().span();
            let last = part.simple.iter().next_back().map_or(first, Simple::span);
            let compound = Span::new(first.start_offset, last.end_offset);
            let compound = self.nodes.add(node, Kind::SimpleSelector, Some(compound));
            for simple in &part.simple {
                self.simple(compound, simple);
            }
        }
    }

    fn simple(&mut self, parent: NodeId, simple: &Simple) {
        let (kind, name) = match simple {
            Simple::NamespacedType { name, .. } => {
                let named = name.text(self.text) != "*";
                (Kind::ElementName, named.then_some(*name))
            }
            Simple::Type(span) => (Kind::ElementName, Some(*span)),
            Simple::Universal(_) => (Kind::ElementName, None),
            Simple::Nesting(_) => (Kind::Combinator, None),
            Simple::Nth(_) => (Kind::Node, None),
            Simple::Class { name, .. } => (Kind::Class, Some(*name)),
            Simple::Identifier { .. } => (Kind::Id, None),
            Simple::Attribute { .. } => (Kind::Attribute, None),
            Simple::PseudoClass { name, .. } | Simple::PseudoElement { name, .. } => {
                (Kind::Pseudo, Some(*name))
            }
        };
        let node = self.nodes.add(parent, kind, Some(simple.span()));
        if let Simple::NamespacedType { span, name } = simple {
            let prefix = Span::new(span.start_offset, name.start_offset);
            let prefix_node = self.nodes.add(node, Kind::NamespacePrefix, Some(prefix));
            // The prefix without its `|`, which `*` and an empty prefix leave out.
            let tokens = language_service::tokens(self.text, prefix);
            if let Some(first) = tokens.first().filter(|token| token.kind == Token::Ident) {
                self.nodes
                    .add(prefix_node, Kind::Identifier, Some(first.span));
            }
        }
        if let Some(name) = name {
            self.nodes.add(node, Kind::Identifier, Some(name));
        }
        match simple {
            Simple::Attribute { span, name, .. } => self.attribute(node, *span, *name),
            Simple::PseudoClass {
                arguments: Some(arguments),
                selectors,
                ..
            } if selectors.is_empty() => self.arguments(node, *arguments),
            _ => {}
        }
        if let Simple::PseudoClass { selectors, .. } | Simple::PseudoElement { selectors, .. } =
            simple
            && let (Some(first), Some(last)) = (selectors.first(), selectors.last())
        {
            let span = Span::new(first.span.start_offset, last.span.end_offset);
            let list = self.nodes.add(node, Kind::Node, Some(span));
            for selector in selectors {
                self.selector(list, selector);
            }
        }
    }

    /// The name, the operator and the value of the attribute selector `node`.
    fn attribute(&mut self, node: NodeId, span: Span, name: Span) {
        self.nodes.add(node, Kind::Identifier, Some(name));
        let rest = Span::new(name.end_offset, span.end_offset);
        let tokens = language_service::tokens(self.text, rest);
        let mut at = 0;
        if let Some(operator) = expression::operator(self.nodes, &tokens, self.text, &mut at) {
            self.nodes.attach(node, operator);
            if let Some(value) = expression::binary(self.nodes, &tokens, self.text, &mut at) {
                self.nodes.attach(node, value);
            }
        }
    }

    /// The arguments of a pseudo-class the compiler reads no selectors in, such as `2n + 1` or
    /// `en`: names alone the parser reads as selectors, anything else as terms.
    fn arguments(&mut self, node: NodeId, arguments: Span) {
        let tokens = language_service::tokens(self.text, arguments);
        let names = (tokens.iter()).all(|token| matches!(token.kind, Token::Ident | Token::Comma));
        if !names {
            for read in expression::nth(self.nodes, &tokens, self.text) {
                self.nodes.attach(node, read);
            }
            return;
        }
        let spanning = |tokens: &[Scanned]| Some(tokens.first()?.span.to(tokens.last()?.span));
        let Some(all) = spanning(&tokens) else {
            return;
        };
        let list = self.nodes.add(node, Kind::Node, Some(all));
        for group in tokens.split(|token| token.kind == Token::Comma) {
            let Some(span) = spanning(group) else {
                continue;
            };
            let selector = self.nodes.add(list, Kind::Selector, Some(span));
            for name in group {
                let compound = self
                    .nodes
                    .add(selector, Kind::SimpleSelector, Some(name.span));
                let element = self.nodes.add(compound, Kind::ElementName, Some(name.span));
                self.nodes.add(element, Kind::Identifier, Some(name.span));
            }
        }
    }

    /// A declaration, which the next item or the end of its block follows at `next`.
    fn declaration(&mut self, parent: NodeId, declaration: &Declaration, next: u32) {
        let property = declaration.property;
        let custom = property.text(self.text).starts_with("--");
        let between = Span::new(property.end_offset, declaration.value.start_offset);
        let colon = (language_service::tokens(self.text, between).iter())
            .find(|token| token.kind == Token::Colon)
            .map_or(property.end_offset, |token| token.span.start_offset);
        let after = Span::new(
            declaration.span.end_offset,
            next.max(declaration.span.end_offset),
        );
        let semicolon = (language_service::tokens(self.text, after).first())
            .filter(|token| token.kind == Token::Semicolon)
            .map(|token| token.span.start_offset);
        let kind = Kind::Declaration {
            colon,
            semicolon,
            custom,
        };
        let node = self.nodes.alloc(kind, None);
        self.nodes.attach(parent, node);
        let property_node = self.nodes.add(node, Kind::Property, Some(property));
        self.nodes
            .add(property_node, Kind::Identifier, Some(property));
        let tokens = language_service::tokens(self.text, declaration.value);
        let end = expression::value(
            self.nodes,
            node,
            &tokens,
            self.text,
            custom,
            semicolon.is_some(),
        )
        .unwrap_or(colon + 1);
        self.nodes.nodes[node.0 as usize].span = Some(Span::new(property.start_offset, end));
    }
}

#[cfg(test)]
mod tests;
