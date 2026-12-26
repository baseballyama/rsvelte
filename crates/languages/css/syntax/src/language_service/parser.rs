//! `vscode-css-languageservice`'s CSS `Parser`, with its `SCSSParser` and `LESSParser`, which
//! build their nodes and mark their parse errors as they recover from them. The methods keep
//! upstream's names and order; a method SCSS or Less overrides turns to their module first.

use std::borrow::Cow;

use rsvelte_kernel::source::positions::Span;

use super::scanner::{Dialect, Scanner, Token, TokenType};
use super::tree::{NodeId, NodeType, ParseError, Tree};

mod at_rules;
mod conditions;
mod declarations;
mod less;
mod scss;
mod selectors;
mod values;

#[cfg(test)]
mod tests;

/// Parses `span` of `source` as a style sheet in `dialect`.
#[must_use]
pub fn parse(source: &str, span: Span, dialect: Dialect) -> Tree {
    let mut scanner = Scanner::new(source, span).with_dialect(dialect);
    let token = scanner.scan();
    let mut parser = Parser {
        scanner,
        token,
        prev: None,
        last_error: None,
        tree: Tree::default(),
        dialect,
    };
    parser.parse_stylesheet();
    parser.tree
}

type Parsed = Option<NodeId>;

struct Parser<'a> {
    scanner: Scanner<'a>,
    token: Token,
    prev: Option<Token>,
    /// The token of the last error, which gets no second one.
    last_error: Option<u32>,
    tree: Tree,
    dialect: Dialect,
}

#[derive(Clone, Copy)]
struct Mark {
    prev: Option<Token>,
    token: Token,
    position: u32,
}

/// Where a body's declarations come from.
#[derive(Clone, Copy)]
enum Body {
    RuleSet,
    KeyframeSelector,
    Declaration,
    StartingStyle(bool),
    Layer(bool),
    Supports(bool),
    Media(bool),
    Scope,
    Page,
    Statement,
    Container(bool),
    /// SCSS's `@function` body.
    Function,
    /// A keyframe selector or a rule set's declaration: SCSS's `@include` content, Less's
    /// detached rule set.
    KeyframeOrRuleSet,
    /// Less's mixin body.
    Mixin,
}

const NONE: &[TokenType] = &[];

/// `/^[\w-]/`.
fn starts_with_word_char(text: &str) -> bool {
    text.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl<'a> Parser<'a> {
    fn text(&self) -> Cow<'a, str> {
        self.scanner.text(&self.token)
    }

    /// Whether the token's text, in lower case, is `text`, with upstream's length test.
    fn text_is(&self, text: &str) -> bool {
        let own = self.text();
        own.encode_utf16().count() == text.len() && own.to_lowercase() == text
    }

    fn peek_ident(&self, text: &str) -> bool {
        self.token.kind == TokenType::Ident && self.text_is(text)
    }

    fn peek_keyword(&self, text: &str) -> bool {
        self.token.kind == TokenType::AtKeyword && self.text_is(text)
    }

    fn peek_delim(&self, text: &str) -> bool {
        self.token.kind == TokenType::Delim && self.text() == text
    }

    fn peek(&self, kind: TokenType) -> bool {
        self.token.kind == kind
    }

    fn peek_one(&self, kinds: &[TokenType]) -> bool {
        kinds.contains(&self.token.kind)
    }

    fn has_whitespace(&self) -> bool {
        self.prev
            .is_some_and(|prev| prev.end() != self.token.offset)
    }

    fn consume_token(&mut self) {
        self.prev = Some(self.token);
        self.token = self.scanner.scan();
    }

    fn accept_unicode_range(&mut self) -> bool {
        match self.scanner.try_scan_unicode() {
            Some(token) => {
                self.prev = Some(token);
                self.token = self.scanner.scan();
                true
            }
            None => false,
        }
    }

    const fn mark(&self) -> Mark {
        Mark {
            prev: self.prev,
            token: self.token,
            position: self.scanner.position(),
        }
    }

    const fn restore_at_mark(&mut self, mark: Mark) {
        self.prev = mark.prev;
        self.token = mark.token;
        self.scanner.go_back_to(mark.position);
    }

    fn accept_one_keyword(&mut self, keywords: &[&str]) -> bool {
        if self.token.kind == TokenType::AtKeyword && keywords.iter().any(|k| self.text_is(k)) {
            self.consume_token();
            return true;
        }
        false
    }

    fn accept(&mut self, kind: TokenType) -> bool {
        if self.token.kind == kind {
            self.consume_token();
            return true;
        }
        false
    }

    fn accept_ident(&mut self, text: &str) -> bool {
        if self.peek_ident(text) {
            self.consume_token();
            return true;
        }
        false
    }

    fn accept_delim(&mut self, text: &str) -> bool {
        if self.peek_delim(text) {
            self.consume_token();
            return true;
        }
        false
    }

    fn accept_keyword(&mut self, text: &str) -> bool {
        if self.peek_keyword(text) {
            self.consume_token();
            return true;
        }
        false
    }

    /// `acceptRegexp`: accepts a token of any type whose text `matches`.
    fn accept_matching(&mut self, matches: impl Fn(&str) -> bool) -> bool {
        if matches(&self.text()) {
            self.consume_token();
            return true;
        }
        false
    }

    /// `try`: what `parse` gives, or none and the parser where it was.
    fn attempt(&mut self, parse: impl FnOnce(&mut Self) -> Parsed) -> Parsed {
        let mark = self.mark();
        let parsed = parse(self);
        if parsed.is_none() {
            self.restore_at_mark(mark);
        }
        parsed
    }

    fn accept_unquoted_string(&mut self) -> bool {
        let position = self.scanner.position();
        self.scanner.go_back_to(self.token.offset);
        if let Some(unquoted) = self.scanner.scan_unquoted_string() {
            self.token = unquoted;
            self.consume_token();
            return true;
        }
        self.scanner.go_back_to(position);
        false
    }

    fn resync(&mut self, tokens: &[TokenType], stop: &[TokenType]) -> bool {
        loop {
            if tokens.contains(&self.token.kind) {
                self.consume_token();
                return true;
            }
            if stop.contains(&self.token.kind) {
                return true;
            }
            if self.token.kind == TokenType::Eof {
                return false;
            }
            self.token = self.scanner.scan();
        }
    }

    fn create(&mut self, kind: NodeType) -> NodeId {
        self.tree.alloc(
            kind,
            i64::from(self.token.offset),
            i64::from(self.token.len),
        )
    }

    fn finish(&mut self, node: NodeId) -> NodeId {
        if self.tree.get(node).is_list {
            return node;
        }
        if let Some(prev) = self.prev {
            let end = i64::from(prev.end());
            let node = self.tree.get_mut(node);
            node.length = if end > node.offset {
                end - node.offset
            } else {
                0
            };
        }
        node
    }

    fn finish_error(&mut self, node: NodeId, error: ParseError) -> NodeId {
        self.mark_error(node, error);
        self.finish(node)
    }

    fn finish_resync(
        &mut self,
        node: NodeId,
        error: ParseError,
        tokens: &[TokenType],
        stop: &[TokenType],
    ) -> NodeId {
        self.mark_error(node, error);
        self.resync(tokens, stop);
        self.finish(node)
    }

    fn mark_error(&mut self, node: NodeId, error: ParseError) {
        if self.last_error != Some(self.token.id) && !self.tree.get(node).is_list {
            let span = self.token.span();
            self.tree
                .get_mut(node)
                .issues
                .push(super::tree::Marker { error, span });
            self.last_error = Some(self.token.id);
        }
    }

    fn mark_error_resync(
        &mut self,
        node: NodeId,
        error: ParseError,
        tokens: &[TokenType],
        stop: &[TokenType],
    ) {
        self.mark_error(node, error);
        self.resync(tokens, stop);
    }

    fn add(&mut self, parent: NodeId, child: Parsed) -> bool {
        self.tree.add(parent, child)
    }

    fn parse_stylesheet(&mut self) -> NodeId {
        let node = self.create(NodeType::Stylesheet);
        while let Some(charset) = self.parse_charset() {
            self.add(node, Some(charset));
        }
        let mut in_recovery = false;
        loop {
            let mut has_match = true;
            while has_match {
                has_match = false;
                if let Some(statement) = self.parse_stylesheet_statement(false) {
                    self.add(node, Some(statement));
                    has_match = true;
                    in_recovery = false;
                    if !self.peek(TokenType::Eof)
                        && self.needs_semicolon_after(statement)
                        && !self.accept(TokenType::SemiColon)
                    {
                        self.mark_error(node, ParseError::SemiColonExpected);
                    }
                }
                while self.accept(TokenType::SemiColon)
                    || self.accept(TokenType::Cdo)
                    || self.accept(TokenType::Cdc)
                {
                    has_match = true;
                    in_recovery = false;
                }
            }
            if self.peek(TokenType::Eof) {
                break;
            }
            if !in_recovery {
                let error = if self.peek(TokenType::AtKeyword) {
                    ParseError::UnknownAtRule
                } else {
                    ParseError::RuleOrSelectorExpected
                };
                self.mark_error(node, error);
                in_recovery = true;
            }
            self.consume_token();
            if self.peek(TokenType::Eof) {
                break;
            }
        }
        self.finish(node)
    }

    fn parse_stylesheet_statement(&mut self, nested: bool) -> Parsed {
        match self.dialect {
            Dialect::Standard => {}
            Dialect::Scss => return self.scss_stylesheet_statement(nested),
            Dialect::Less => return self.less_stylesheet_statement(nested),
        }
        if self.peek(TokenType::AtKeyword) {
            return self.parse_stylesheet_at_statement(nested);
        }
        self.parse_ruleset(nested)
    }

    fn parse_stylesheet_at_statement(&mut self, nested: bool) -> Parsed {
        self.parse_import()
            .or_else(|| self.parse_media(nested))
            .or_else(|| self.parse_scope())
            .or_else(|| self.parse_page())
            .or_else(|| self.parse_font_face())
            .or_else(|| self.parse_keyframe())
            .or_else(|| self.parse_supports(nested))
            .or_else(|| self.parse_layer(nested))
            .or_else(|| self.parse_property_at_rule())
            .or_else(|| self.parse_view_port())
            .or_else(|| self.parse_namespace())
            .or_else(|| self.parse_document())
            .or_else(|| self.parse_container(nested))
            .or_else(|| self.parse_starting_style_at_rule(nested))
            .or_else(|| self.parse_unknown_at_rule())
    }

    fn try_parse_ruleset(&mut self, nested: bool) -> Parsed {
        let mark = self.mark();
        if self.parse_selector(nested).is_some() {
            while self.accept(TokenType::Comma) && self.parse_selector(nested).is_some() {}
            if self.accept(TokenType::CurlyL) {
                self.restore_at_mark(mark);
                return self.parse_ruleset(nested);
            }
        }
        self.restore_at_mark(mark);
        None
    }

    fn parse_ruleset(&mut self, nested: bool) -> Parsed {
        let node = self.create(NodeType::Ruleset);
        let selectors = self.tree.list(node);
        let first = self.parse_selector(nested);
        if !self.add(selectors, first) {
            return None;
        }
        while self.accept(TokenType::Comma) {
            let next = self.parse_selector(nested);
            if !self.add(selectors, next) {
                return Some(self.finish_error(node, ParseError::SelectorExpected));
            }
        }
        Some(self.parse_body(node, Body::RuleSet))
    }

    fn parse_rule_set_declaration_at_statement(&mut self) -> Parsed {
        self.parse_media(true)
            .or_else(|| self.parse_scope())
            .or_else(|| self.parse_supports(true))
            .or_else(|| self.parse_layer(true))
            .or_else(|| self.parse_container(true))
            .or_else(|| self.parse_starting_style_at_rule(true))
            .or_else(|| self.parse_unknown_at_rule())
    }

    fn parse_rule_set_declaration(&mut self) -> Parsed {
        match self.dialect {
            Dialect::Standard => {}
            Dialect::Scss => return self.scss_rule_set_declaration(),
            Dialect::Less => return self.less_rule_set_declaration(),
        }
        if self.peek(TokenType::AtKeyword) {
            return self.parse_rule_set_declaration_at_statement();
        }
        if !self.peek(TokenType::Ident) {
            return self.parse_ruleset(true);
        }
        self.try_parse_ruleset(true)
            .or_else(|| self.parse_declaration(None, false))
    }

    fn needs_semicolon_after(&self, node: NodeId) -> bool {
        let node = self.tree.get(node);
        let holds = |kind| (node.children.iter()).any(|&child| self.tree.get(child).kind == kind);
        match node.kind {
            NodeType::ExtendsReference
            | NodeType::MixinContentReference
            | NodeType::ReturnStatement
            | NodeType::MediaQuery
            | NodeType::Debug
            | NodeType::Import
            | NodeType::CustomPropertyDeclaration => true,
            NodeType::VariableDeclaration => !node.detached,
            NodeType::MixinReference => !holds(NodeType::MixinContentDeclaration),
            NodeType::Declaration => !holds(NodeType::NestedProperties),
            _ => false,
        }
    }

    /// The declarations of a body, as `body` reads each.
    fn parse_body_declaration(&mut self, body: Body) -> Parsed {
        match body {
            Body::RuleSet => self.parse_rule_set_declaration(),
            Body::KeyframeSelector => self.parse_keyframe_selector(),
            Body::Declaration => self.parse_declaration(None, false),
            Body::Media(nested) if self.dialect == Dialect::Less => {
                self.less_media_declaration(nested)
            }
            Body::StartingStyle(nested)
            | Body::Layer(nested)
            | Body::Supports(nested)
            | Body::Media(nested)
            | Body::Container(nested) => self.parse_nested_declaration(nested),
            Body::Scope => self.parse_nested_declaration(true),
            Body::Page => self
                .parse_page_margin_box()
                .or_else(|| self.parse_rule_set_declaration()),
            Body::Statement => self.parse_stylesheet_statement(false),
            Body::Function => self.scss_function_body_declaration(),
            Body::KeyframeOrRuleSet => self
                .try_parse_keyframe_selector()
                .or_else(|| self.parse_rule_set_declaration()),
            Body::Mixin => self
                .parse_font_face()
                .or_else(|| self.parse_rule_set_declaration()),
        }
    }

    /// The declarations of `@starting-style`, `@layer`, `@supports`, `@media`, `@scope` and
    /// `@container`, which read alike.
    fn parse_nested_declaration(&mut self, nested: bool) -> Parsed {
        if nested {
            return self
                .try_parse_ruleset(true)
                .or_else(|| self.try_to_parse_declaration(None))
                .or_else(|| self.parse_stylesheet_statement(true));
        }
        self.parse_stylesheet_statement(false)
    }

    fn parse_declarations(&mut self, body: Body) -> Parsed {
        let node = self.create(NodeType::Declarations);
        if !self.accept(TokenType::CurlyL) {
            return None;
        }
        let mut declaration = self.parse_body_declaration(body);
        while let Some(current) = declaration
            && self.add(node, Some(current))
        {
            if self.peek(TokenType::CurlyR) {
                break;
            }
            if self.needs_semicolon_after(current) && !self.accept(TokenType::SemiColon) {
                return Some(self.finish_resync(
                    node,
                    ParseError::SemiColonExpected,
                    &[TokenType::SemiColon, TokenType::CurlyR],
                    NONE,
                ));
            }
            if let Some(prev) = self.prev.filter(|prev| prev.kind == TokenType::SemiColon) {
                self.tree.get_mut(current).semicolon = Some(prev.offset);
            }
            while self.accept(TokenType::SemiColon) {}
            declaration = self.parse_body_declaration(body);
        }
        if !self.accept(TokenType::CurlyR) {
            return Some(self.finish_resync(
                node,
                ParseError::RightCurlyExpected,
                &[TokenType::CurlyR, TokenType::SemiColon],
                NONE,
            ));
        }
        Some(self.finish(node))
    }

    fn parse_body(&mut self, node: NodeId, body: Body) -> NodeId {
        let declarations = self.parse_declarations(body);
        if !self.tree.set(node, declarations, None) {
            return self.finish_resync(
                node,
                ParseError::LeftCurlyExpected,
                &[TokenType::CurlyR, TokenType::SemiColon],
                NONE,
            );
        }
        self.finish(node)
    }

    fn parse_charset(&mut self) -> Parsed {
        if !self.peek(TokenType::Charset) {
            return None;
        }
        let node = self.create(NodeType::Undefined);
        self.consume_token();
        if !self.accept(TokenType::String) {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        if !self.accept(TokenType::SemiColon) {
            return Some(self.finish_error(node, ParseError::SemiColonExpected));
        }
        Some(self.finish(node))
    }
}
