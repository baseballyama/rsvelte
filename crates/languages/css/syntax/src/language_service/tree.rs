//! The nodes `vscode-css-languageservice`'s parser builds (`cssNodes`), with the parse errors it
//! marks on them.

use rsvelte_kernel::source::positions::Span;

/// `NodeType`, for the nodes the CSS, SCSS and Less parsers build.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NodeType {
    Undefined,
    Identifier,
    Stylesheet,
    Ruleset,
    Selector,
    SimpleSelector,
    SelectorCombinator,
    SelectorCombinatorParent,
    SelectorCombinatorSibling,
    SelectorCombinatorAllSiblings,
    SelectorCombinatorShadowPiercingDescendant,
    Page,
    PageBoxMarginBox,
    ClassSelector,
    IdentifierSelector,
    ElementNameSelector,
    PseudoSelector,
    AttributeSelector,
    Declaration,
    Declarations,
    Property,
    Expression,
    BinaryExpression,
    Term,
    Operator,
    StringLiteral,
    UriLiteral,
    Function,
    NumericValue,
    HexColorValue,
    RatioValue,
    Prio,
    Media,
    Scope,
    Keyframe,
    FontFace,
    Import,
    Namespace,
    MediaQuery,
    MediaCondition,
    MediaFeature,
    FunctionArgument,
    KeyframeSelector,
    ViewPort,
    Document,
    CustomPropertyDeclaration,
    CustomPropertySet,
    Supports,
    SupportsCondition,
    NamespacePrefix,
    GridLine,
    UnknownAtRule,
    UnicodeRange,
    Layer,
    LayerNameList,
    LayerName,
    PropertyAtRule,
    Container,
    SelectorList,
    StartingStyleAtRule,
    SelectorInterpolation,
    EscapedValue,
    MixinDeclaration,
    MixinReference,
    VariableName,
    VariableDeclaration,
    Interpolation,
    NestedProperties,
    ExtendsReference,
    SelectorPlaceholder,
    Debug,
    If,
    Else,
    For,
    Each,
    While,
    MixinContentReference,
    MixinContentDeclaration,
    FunctionDeclaration,
    ReturnStatement,
    FunctionParameter,
    ListEntry,
    Plugin,
    Use,
    ModuleConfiguration,
    Forward,
    ForwardVisibility,
    Module,
    ModuleConfig,
}

/// A parse error (`ParseError` of `cssErrors`, and `SCSSParseError`): its rule's id and its
/// message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParseError {
    NumberExpected,
    ConditionExpected,
    RuleOrSelectorExpected,
    ColonExpected,
    SemiColonExpected,
    TermExpected,
    ExpressionExpected,
    OperatorExpected,
    IdentifierExpected,
    PercentageExpected,
    UriOrStringExpected,
    UriExpected,
    PropertyValueExpected,
    LeftCurlyExpected,
    RightCurlyExpected,
    LeftSquareBracketExpected,
    RightSquareBracketExpected,
    LeftParenthesisExpected,
    RightParenthesisExpected,
    UnknownAtRule,
    SelectorExpected,
    MediaQueryExpected,
    IfConditionExpected,
    DotExpected,
    VariableNameExpected,
    VariableValueExpected,
    UnknownKeyword,
    StringLiteralExpected,
    IdentifierOrWildcardExpected,
    WildcardExpected,
    IdentifierOrVariableExpected,
    FromExpected,
    ThroughOrToExpected,
    InExpected,
}

impl ParseError {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::NumberExpected => "css-numberexpected",
            Self::ConditionExpected => "css-conditionexpected",
            Self::RuleOrSelectorExpected => "css-ruleorselectorexpected",
            Self::ColonExpected => "css-colonexpected",
            Self::SemiColonExpected => "css-semicolonexpected",
            Self::TermExpected => "css-termexpected",
            Self::ExpressionExpected => "css-expressionexpected",
            Self::OperatorExpected => "css-operatorexpected",
            Self::IdentifierExpected => "css-identifierexpected",
            Self::PercentageExpected => "css-percentageexpected",
            Self::UriOrStringExpected => "css-uriorstringexpected",
            Self::UriExpected => "css-uriexpected",
            Self::PropertyValueExpected => "css-propertyvalueexpected",
            Self::LeftCurlyExpected => "css-lcurlyexpected",
            Self::RightCurlyExpected => "css-rcurlyexpected",
            // Upstream swaps the ids of the two brackets.
            Self::LeftSquareBracketExpected => "css-rbracketexpected",
            Self::RightSquareBracketExpected => "css-lbracketexpected",
            Self::LeftParenthesisExpected => "css-lparentexpected",
            Self::RightParenthesisExpected => "css-rparentexpected",
            Self::UnknownAtRule => "css-unknownatrule",
            Self::SelectorExpected => "css-selectorexpected",
            Self::MediaQueryExpected => "css-mediaqueryexpected",
            Self::IfConditionExpected => "css-ifconditionexpected",
            Self::DotExpected => "css-dotexpected",
            Self::VariableNameExpected => "css-varnameexpected",
            Self::VariableValueExpected => "css-varvalueexpected",
            Self::UnknownKeyword => "css-unknownkeyword",
            Self::StringLiteralExpected => "css-stringliteralexpected",
            Self::IdentifierOrWildcardExpected => "css-idorwildcardexpected",
            Self::WildcardExpected => "css-wildcardexpected",
            Self::IdentifierOrVariableExpected => "css-idorvarexpected",
            // Upstream gives `'in' expected` the id of `'from' expected`.
            Self::FromExpected | Self::InExpected => "scss-fromexpected",
            Self::ThroughOrToExpected => "scss-throughexpected",
        }
    }

    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::NumberExpected => "number expected",
            Self::ConditionExpected => "condition expected",
            Self::RuleOrSelectorExpected => "at-rule or selector expected",
            Self::ColonExpected => "colon expected",
            Self::SemiColonExpected => "semi-colon expected",
            Self::TermExpected => "term expected",
            Self::ExpressionExpected => "expression expected",
            Self::OperatorExpected => "operator expected",
            Self::IdentifierExpected => "identifier expected",
            Self::PercentageExpected => "percentage expected",
            Self::UriOrStringExpected => "uri or string expected",
            Self::UriExpected => "URI expected",
            Self::PropertyValueExpected => "property value expected",
            Self::LeftCurlyExpected => "{ expected",
            Self::RightCurlyExpected => "} expected",
            Self::LeftSquareBracketExpected => "[ expected",
            Self::RightSquareBracketExpected => "] expected",
            Self::LeftParenthesisExpected => "( expected",
            Self::RightParenthesisExpected => ") expected",
            Self::UnknownAtRule => "at-rule unknown",
            Self::SelectorExpected => "selector expected",
            Self::MediaQueryExpected => "media query expected",
            Self::IfConditionExpected => "if condition expected",
            Self::DotExpected => "dot expected",
            Self::VariableNameExpected => "variable name expected",
            Self::VariableValueExpected => "variable value expected",
            Self::UnknownKeyword => "unknown keyword",
            Self::StringLiteralExpected => "string literal expected",
            Self::IdentifierOrWildcardExpected => "identifier or wildcard expected",
            Self::WildcardExpected => "wildcard expected",
            Self::IdentifierOrVariableExpected => "identifier or variable expected",
            Self::FromExpected => "'from' expected",
            Self::ThroughOrToExpected => "'through' or 'to' expected",
            Self::InExpected => "'in' expected",
        }
    }
}

/// A parse error and the token it is marked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marker {
    pub error: ParseError,
    pub span: Span,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct NodeId(pub(crate) u32);

#[derive(Debug)]
pub struct Node {
    pub kind: NodeType,
    /// Where the node starts, or -1 for a list with nothing in it.
    pub offset: i64,
    /// Its length, or -1 for a list with nothing in it.
    pub length: i64,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub issues: Vec<Marker>,
    /// A list of the children its parent holds as one field, such as a rule's selectors.
    pub is_list: bool,
    /// A declaration's `:`.
    pub colon: Option<u32>,
    /// The `;` after a declaration.
    pub semicolon: Option<u32>,
    /// A Less variable declaration whose value is a detached rule set, which needs no `;`.
    pub detached: bool,
}

impl Node {
    #[must_use]
    pub const fn end(&self) -> i64 {
        self.offset + self.length
    }

    /// The node's span; `None` for a list with nothing in it.
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        let start = u32::try_from(self.offset).ok()?;
        let end = u32::try_from(self.end())
            .ok()
            .filter(|_| self.length >= 0)?;
        Some(Span::new(start, end))
    }
}

/// A parsed sheet: its nodes, of which the first is the sheet.
#[derive(Debug, Default)]
pub struct Tree {
    pub(crate) nodes: Vec<Node>,
}

impl Tree {
    pub const ROOT: NodeId = NodeId(0);

    #[must_use]
    pub fn get(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub(crate) fn get_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0 as usize]
    }

    pub(crate) fn alloc(&mut self, kind: NodeType, offset: i64, length: i64) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind,
            offset,
            length,
            parent: None,
            children: Vec::new(),
            issues: Vec::new(),
            is_list: false,
            colon: None,
            semicolon: None,
            detached: false,
        });
        id
    }

    /// `adoptChild`: moves `child` to `parent`, at `index` or at the end.
    pub(crate) fn adopt(&mut self, parent: NodeId, child: NodeId, index: Option<usize>) {
        if let Some(old) = self.get(child).parent {
            let siblings = &mut self.get_mut(old).children;
            if let Some(at) = siblings.iter().position(|&c| c == child) {
                siblings.remove(at);
            }
        }
        self.get_mut(child).parent = Some(parent);
        let children = &mut self.get_mut(parent).children;
        match index {
            Some(index) => children.insert(index.min(children.len()), child),
            None => children.push(child),
        }
    }

    /// `setNode`: adopts `child` where there is one, without growing `parent` over it.
    pub(crate) fn set(
        &mut self,
        parent: NodeId,
        child: Option<NodeId>,
        index: Option<usize>,
    ) -> bool {
        child.is_some_and(|child| {
            self.adopt(parent, child, index);
            true
        })
    }

    /// `addChild`: adopts `child` where there is one and grows `parent` over it.
    pub(crate) fn add(&mut self, parent: NodeId, child: Option<NodeId>) -> bool {
        let Some(child) = child else {
            return false;
        };
        self.adopt(parent, child, None);
        let (offset, end) = (self.get(child).offset, self.get(child).end());
        let node = self.get_mut(parent);
        if offset < node.offset || node.offset == -1 {
            node.offset = offset;
        }
        if end > node.end() || node.length == -1 {
            node.length = end - node.offset;
        }
        true
    }

    /// A list `parent` holds as a field (`Nodelist`), adopted at the end of its children.
    pub(crate) fn list(&mut self, parent: NodeId) -> NodeId {
        let list = self.alloc(NodeType::Undefined, -1, -1);
        self.get_mut(list).is_list = true;
        self.adopt(parent, list, None);
        list
    }

    /// `isErroneous`: whether the node, or with `deep` one below it, has an issue.
    #[must_use]
    pub fn is_erroneous(&self, id: NodeId, deep: bool) -> bool {
        let node = self.get(id);
        !node.issues.is_empty()
            || (deep && node.children.iter().any(|&c| self.is_erroneous(c, true)))
    }

    /// Every node of the sheet, each before its children (`accept`).
    pub fn walk(&self) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = if self.nodes.is_empty() {
            Vec::new()
        } else {
            vec![Self::ROOT]
        };
        std::iter::from_fn(move || {
            let id = stack.pop()?;
            stack.extend(self.get(id).children.iter().rev());
            Some(id)
        })
    }

    /// The parse errors of the sheet, in the order `ParseErrorCollector` collects them.
    #[must_use]
    pub fn parse_errors(&self) -> Vec<Marker> {
        self.walk()
            .flat_map(|id| self.get(id).issues.iter().copied())
            .collect()
    }
}
