//! A component's style sheet as the official Svelte language server's CSS parser builds it: the
//! nodes of `vscode-css-languageservice`, each with its span, parent and children, which its
//! editor features walk.

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::language_service::scanner::Dialect;
use rsvelte_stylesheet_syntax::language_service::tree::{self, NodeType, Tree};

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
    /// A list of nodes its parent holds as one field: a rule's selectors, or a function's
    /// arguments.
    List,
    /// The selectors in a pseudo-class's parentheses, or in a `@scope`'s.
    SelectorList,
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
        colon: Option<u32>,
        semicolon: Option<u32>,
        custom: bool,
    },
    /// `$name: value` in SCSS, or `@name: value` in Less.
    VariableDeclaration {
        colon: Option<u32>,
        semicolon: Option<u32>,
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
    /// Another at-rule, of the type the parser gives it.
    AtRule(NodeType),
    /// Another node with a type, such as a grid line's names.
    Other(NodeType),
    /// A node without a type, such as a unary operator or a value in parentheses.
    Node,
}

impl Kind {
    fn of(node: &tree::Node) -> Self {
        match node.kind {
            NodeType::Undefined if node.is_list => Self::List,
            NodeType::Undefined => Self::Node,
            NodeType::Identifier => Self::Identifier,
            NodeType::Stylesheet => Self::Stylesheet,
            NodeType::Ruleset => Self::RuleSet,
            NodeType::Selector => Self::Selector,
            NodeType::SimpleSelector => Self::SimpleSelector,
            NodeType::SelectorCombinator
            | NodeType::SelectorCombinatorParent
            | NodeType::SelectorCombinatorSibling
            | NodeType::SelectorCombinatorAllSiblings
            | NodeType::SelectorCombinatorShadowPiercingDescendant => Self::Combinator,
            NodeType::ClassSelector => Self::Class,
            NodeType::IdentifierSelector => Self::Id,
            NodeType::ElementNameSelector => Self::ElementName,
            NodeType::PseudoSelector => Self::Pseudo,
            NodeType::AttributeSelector => Self::Attribute,
            NodeType::Declaration | NodeType::CustomPropertyDeclaration => Self::Declaration {
                colon: node.colon,
                semicolon: node.semicolon,
                custom: node.kind == NodeType::CustomPropertyDeclaration,
            },
            NodeType::VariableDeclaration => Self::VariableDeclaration {
                colon: node.colon,
                semicolon: node.semicolon,
            },
            NodeType::Declarations => Self::Declarations,
            NodeType::Property => Self::Property,
            NodeType::Expression => Self::Expression,
            NodeType::BinaryExpression => Self::BinaryExpression,
            NodeType::Term => Self::Term,
            NodeType::Operator => Self::Operator,
            NodeType::StringLiteral => Self::StringLiteral,
            NodeType::UriLiteral => Self::Uri,
            NodeType::Function => Self::Function,
            NodeType::NumericValue => Self::Numeric,
            NodeType::HexColorValue => Self::HexColor,
            NodeType::RatioValue => Self::RatioValue,
            NodeType::Prio => Self::Prio,
            NodeType::Media => Self::Media,
            NodeType::MediaQuery => Self::MediaQuery,
            NodeType::MediaCondition => Self::MediaCondition,
            NodeType::MediaFeature => Self::MediaFeature,
            NodeType::FunctionArgument => Self::FunctionArgument,
            NodeType::KeyframeSelector => Self::KeyframeSelector,
            NodeType::Keyframe => Self::Keyframe,
            NodeType::Supports => Self::Supports,
            NodeType::SupportsCondition => Self::SupportsCondition,
            NodeType::NamespacePrefix => Self::NamespacePrefix,
            NodeType::UnknownAtRule => Self::UnknownAtRule,
            NodeType::SelectorList => Self::SelectorList,
            NodeType::Page
            | NodeType::PageBoxMarginBox
            | NodeType::FontFace
            | NodeType::Import
            | NodeType::Namespace
            | NodeType::ViewPort
            | NodeType::Document
            | NodeType::Layer
            | NodeType::PropertyAtRule
            | NodeType::Container
            | NodeType::Scope
            | NodeType::StartingStyleAtRule => Self::AtRule(node.kind),
            other @ (NodeType::CustomPropertySet
            | NodeType::GridLine
            | NodeType::UnicodeRange
            | NodeType::LayerNameList
            | NodeType::LayerName
            | NodeType::SelectorInterpolation
            | NodeType::EscapedValue
            | NodeType::MixinDeclaration
            | NodeType::MixinReference
            | NodeType::VariableName
            | NodeType::Interpolation
            | NodeType::NestedProperties
            | NodeType::ExtendsReference
            | NodeType::SelectorPlaceholder
            | NodeType::Debug
            | NodeType::If
            | NodeType::Else
            | NodeType::For
            | NodeType::Each
            | NodeType::While
            | NodeType::MixinContentReference
            | NodeType::MixinContentDeclaration
            | NodeType::FunctionDeclaration
            | NodeType::ReturnStatement
            | NodeType::FunctionParameter
            | NodeType::ListEntry
            | NodeType::Plugin
            | NodeType::Use
            | NodeType::ModuleConfiguration
            | NodeType::Forward
            | NodeType::ForwardVisibility
            | NodeType::Module
            | NodeType::ModuleConfig) => Self::Other(other),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Nodes {
    nodes: Vec<Node>,
}

pub(crate) const ROOT: NodeId = NodeId(0);

impl Nodes {
    pub(crate) fn new(sheet: &StyleSheet, text: &str) -> Self {
        Self::parse(text, sheet.content)
    }

    /// The nodes of the sheet in `content` of `text`.
    pub(crate) fn parse(text: &str, content: Span) -> Self {
        Self::from_tree(&rsvelte_stylesheet_syntax::language_service::parse(
            text,
            content,
            Dialect::Standard,
        ))
    }

    /// The nodes of `tree` that its sheet holds.
    pub(crate) fn from_tree(tree: &Tree) -> Self {
        let mut nodes = Self { nodes: Vec::new() };
        let mut stack = vec![(Tree::ROOT, None)];
        while let Some((id, parent)) = stack.pop() {
            let node = tree.get(id);
            let own = nodes.alloc(Kind::of(node), node.span());
            if let Some(parent) = parent {
                nodes.attach(parent, own);
            }
            stack.extend(node.children.iter().rev().map(|&child| (child, Some(own))));
        }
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

#[cfg(test)]
mod tests;
