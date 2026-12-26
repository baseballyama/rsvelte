//! `LESSParser`: the methods it overrides, with its mixins in `less/`.

use super::{Body, NONE, Parsed, Parser, starts_with_word_char};
use crate::language_service::scanner::TokenType;
use crate::language_service::tree::{NodeId, NodeType, ParseError};

mod mixins;

impl Parser<'_> {
    pub(super) fn less_stylesheet_statement(&mut self, nested: bool) -> Parsed {
        if self.peek(TokenType::AtKeyword) {
            return self
                .less_variable_declaration()
                .or_else(|| self.less_plugin())
                .or_else(|| self.parse_stylesheet_at_statement(nested));
        }
        self.less_try_mixin_declaration()
            .or_else(|| self.less_try_mixin_reference(true))
            .or_else(|| self.parse_function())
            .or_else(|| self.parse_ruleset(true))
    }

    pub(super) fn less_import(&mut self) -> Parsed {
        if !self.peek_keyword("@import") && !self.peek_keyword("@import-once") {
            return None;
        }
        let node = self.create(NodeType::Import);
        self.consume_token();
        let resync = &[TokenType::SemiColon];
        if self.accept(TokenType::ParenthesisL) {
            if !self.accept(TokenType::Ident) {
                return Some(self.finish_resync(
                    node,
                    ParseError::IdentifierExpected,
                    resync,
                    NONE,
                ));
            }
            while self.accept(TokenType::Comma) && self.accept(TokenType::Ident) {}
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    resync,
                    NONE,
                ));
            }
        }
        if !self.add_uri_or_string(node) {
            return Some(self.finish_resync(node, ParseError::UriOrStringExpected, resync, NONE));
        }
        if !self.peek(TokenType::SemiColon) && !self.peek(TokenType::Eof) {
            let list = self.parse_media_query_list();
            self.tree.set(node, Some(list), None);
        }
        Some(self.complete_parse_import(node))
    }

    fn less_plugin(&mut self) -> Parsed {
        if !self.peek_keyword("@plugin") {
            return None;
        }
        let node = self.create(NodeType::Plugin);
        self.consume_token();
        let path = self.parse_string_literal();
        if !self.add(node, path) {
            return Some(self.finish_error(node, ParseError::StringLiteralExpected));
        }
        if !self.accept(TokenType::SemiColon) {
            return Some(self.finish_error(node, ParseError::SemiColonExpected));
        }
        Some(self.finish(node))
    }

    pub(super) fn less_media_declaration(&mut self, nested: bool) -> Parsed {
        self.try_parse_ruleset(nested)
            .or_else(|| self.try_to_parse_declaration(None))
            .or_else(|| self.less_try_mixin_declaration())
            .or_else(|| self.less_try_mixin_reference(true))
            .or_else(|| self.less_detached_rule_set_mixin())
            .or_else(|| self.parse_stylesheet_statement(nested))
    }

    /// `_parseVariableDeclaration` with its default `panic`, which resyncs to the end.
    fn less_variable_declaration(&mut self) -> Parsed {
        let node = self.create(NodeType::VariableDeclaration);
        let mark = self.mark();
        let variable = self.less_variable(true, false);
        if !self.tree.set(node, variable, None) {
            return None;
        }
        if !self.accept(TokenType::Colon) {
            self.restore_at_mark(mark);
            return None;
        }
        if let Some(prev) = self.prev {
            self.tree.get_mut(node).colon = Some(prev.offset);
        }
        let detached = self.less_detached_rule_set();
        if self.tree.set(node, detached, None) {
            self.tree.get_mut(node).detached = true;
        } else {
            let value = self.parse_expression(false);
            if !self.tree.set(node, value, None) {
                return Some(self.finish_resync(
                    node,
                    ParseError::VariableValueExpected,
                    NONE,
                    NONE,
                ));
            }
        }
        let prio = self.parse_prio();
        self.add(node, prio);
        if self.peek(TokenType::SemiColon) {
            self.tree.get_mut(node).semicolon = Some(self.token.offset);
        }
        Some(self.finish(node))
    }

    fn less_detached_rule_set(&mut self) -> Parsed {
        let mark = self.mark();
        if self.peek_delim("#") || self.peek_delim(".") {
            self.consume_token();
            if self.has_whitespace() || !self.accept(TokenType::ParenthesisL) {
                self.restore_at_mark(mark);
                return None;
            }
            let node = self.create(NodeType::MixinDeclaration);
            if !self.less_mixin_parameters(node) {
                self.restore_at_mark(mark);
                return None;
            }
        }
        if !self.peek(TokenType::CurlyL) {
            return None;
        }
        let content = self.create(NodeType::Undefined);
        self.parse_body(content, Body::KeyframeOrRuleSet);
        Some(self.finish(content))
    }

    /// The parameters of a mixin after its `(`, and its `)`: false where there is no `)`.
    fn less_mixin_parameters(&mut self, node: NodeId) -> bool {
        let parameters = self.tree.list(node);
        let first = self.less_mixin_parameter();
        if self.add(parameters, first) {
            while self.accept(TokenType::Comma) || self.accept(TokenType::SemiColon) {
                if self.peek(TokenType::ParenthesisR) {
                    break;
                }
                let next = self.less_mixin_parameter();
                if !self.add(parameters, next) {
                    self.mark_error_resync(
                        node,
                        ParseError::IdentifierExpected,
                        NONE,
                        &[TokenType::ParenthesisR],
                    );
                }
            }
        }
        self.accept(TokenType::ParenthesisR)
    }

    /// `_addLookupChildren`: false where a `[` starts no lookup.
    fn less_add_lookup_children(&mut self, node: NodeId) -> bool {
        let first = self.less_lookup_value();
        if !self.add(node, first) {
            return false;
        }
        let mut expects_value = false;
        loop {
            if self.peek(TokenType::BracketL) {
                expects_value = true;
            }
            let next = self.less_lookup_value();
            if !self.add(node, next) {
                break;
            }
            expects_value = false;
        }
        !expects_value
    }

    fn less_lookup_value(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        let mark = self.mark();
        if !self.accept(TokenType::BracketL) {
            self.restore_at_mark(mark);
            return None;
        }
        let key = self
            .less_variable(false, true)
            .or_else(|| self.less_property_identifier(false));
        if (self.add(node, key) && self.accept(TokenType::BracketR))
            || self.accept(TokenType::BracketR)
        {
            return Some(node);
        }
        self.restore_at_mark(mark);
        None
    }

    pub(super) fn less_variable(&mut self, declaration: bool, inside_lookup: bool) -> Parsed {
        let property_reference = !declaration && self.peek_delim("$");
        if !self.peek_delim("@") && !property_reference && !self.peek(TokenType::AtKeyword) {
            return None;
        }
        let node = self.create(NodeType::VariableName);
        let mark = self.mark();
        while self.accept_delim("@") || (!declaration && self.accept_delim("$")) {
            if self.has_whitespace() {
                self.restore_at_mark(mark);
                return None;
            }
        }
        if !self.accept(TokenType::AtKeyword) && !self.accept(TokenType::Ident) {
            self.restore_at_mark(mark);
            return None;
        }
        if !inside_lookup && self.peek(TokenType::BracketL) && !self.less_add_lookup_children(node)
        {
            self.restore_at_mark(mark);
            return None;
        }
        Some(node)
    }

    pub(super) fn less_escaped(&mut self) -> Parsed {
        if self.peek(TokenType::EscapedJavaScript) || self.peek(TokenType::BadEscapedJavaScript) {
            let node = self.create(NodeType::EscapedValue);
            self.consume_token();
            return Some(self.finish(node));
        }
        if !self.peek_delim("~") {
            return None;
        }
        let node = self.create(NodeType::EscapedValue);
        self.consume_token();
        if self.accept(TokenType::String) || self.accept(TokenType::EscapedJavaScript) {
            return Some(self.finish(node));
        }
        Some(self.finish_error(node, ParseError::TermExpected))
    }

    pub(super) fn less_guard_operator(&mut self) -> Parsed {
        let then = if self.peek_delim(">") || self.peek_delim("<") {
            "="
        } else if self.peek_delim("=") {
            "<"
        } else {
            return None;
        };
        let node = self.create(NodeType::Operator);
        self.consume_token();
        self.accept_delim(then);
        Some(node)
    }

    pub(super) fn less_rule_set_declaration(&mut self) -> Parsed {
        if self.peek(TokenType::AtKeyword) {
            return self
                .parse_keyframe()
                .or_else(|| self.parse_media(true))
                .or_else(|| self.parse_import())
                .or_else(|| self.parse_supports(true))
                .or_else(|| self.parse_layer(false))
                .or_else(|| self.parse_property_at_rule())
                .or_else(|| self.parse_container(true))
                .or_else(|| self.less_detached_rule_set_mixin())
                .or_else(|| self.less_variable_declaration())
                .or_else(|| self.parse_rule_set_declaration_at_statement());
        }
        self.less_try_mixin_declaration()
            .or_else(|| self.try_parse_ruleset(true))
            .or_else(|| self.less_try_mixin_reference(true))
            .or_else(|| self.parse_function())
            .or_else(|| self.less_extend())
            .or_else(|| self.parse_declaration(None, false))
    }

    pub(super) fn less_selector(&mut self, nested: bool) -> Parsed {
        let node = self.create(NodeType::Selector);
        let mut content = nested && {
            let combinator = self.parse_combinator();
            self.add(node, combinator)
        };
        loop {
            let simple = self.parse_simple_selector();
            if !self.add(node, simple) {
                break;
            }
            content = true;
            let mark = self.mark();
            // A guard that is not before `{` stays a child: upstream restores the tokens only.
            let guard = self.less_guard();
            if self.add(node, guard) && self.peek(TokenType::CurlyL) {
                break;
            }
            self.restore_at_mark(mark);
            let combinator = self.parse_combinator();
            self.add(node, combinator);
        }
        content.then(|| self.finish(node))
    }

    pub(super) fn less_selector_ident(&mut self) -> Parsed {
        if !self.peek_interpolated_ident() {
            return None;
        }
        let node = self.create(NodeType::SelectorInterpolation);
        self.accept_interpolated_ident(node, false)
            .then(|| self.finish(node))
    }

    pub(super) fn less_property_identifier(&mut self, in_lookup: bool) -> Parsed {
        if !self.peek_interpolated_ident() && !starts_with_word_char(&self.text()) {
            return None;
        }
        let mark = self.mark();
        let node = self.create(NodeType::Identifier);
        let custom = self.accept_delim("-") && self.accept_delim("-");
        let added = match (in_lookup, custom) {
            (false, true) => self.accept_interpolated_ident(node, false),
            (false, false) => self.accept_interpolated_ident(node, true),
            (true, true) => {
                let identifier = self.parse_ident();
                self.add(node, identifier)
            }
            (true, false) => {
                let word = self.parse_word();
                self.add(node, Some(word))
            }
        };
        if !added {
            self.restore_at_mark(mark);
            return None;
        }
        if !in_lookup && !self.has_whitespace() {
            self.accept_delim("+");
            if !self.has_whitespace() {
                self.accept_ident("_");
            }
        }
        Some(self.finish(node))
    }

    /// `_parseRegexp(/^[\w-]+/)`, which gives a node even for no tokens.
    fn parse_word(&mut self) -> NodeId {
        let node = self.create(NodeType::Identifier);
        while self.accept_matching(starts_with_word_char) {}
        self.finish(node)
    }

    fn peek_interpolated_ident(&self) -> bool {
        self.peek(TokenType::Ident)
            || self.peek_delim("@")
            || self.peek_delim("$")
            || self.peek_delim("-")
    }

    /// `_acceptInterpolatedIdent`, with `words` for its `/^[\w-]+/` in place of identifiers.
    fn accept_interpolated_ident(&mut self, node: NodeId, words: bool) -> bool {
        let mut content = false;
        while (if words {
            self.accept_matching(starts_with_word_char)
        } else {
            self.accept(TokenType::Ident)
        }) || {
            let interpolation = self
                .less_interpolation()
                .or_else(|| self.attempt(Self::less_ident_interpolation));
            self.add(node, interpolation)
        } {
            content = true;
            if self.has_whitespace() {
                break;
            }
        }
        content
    }

    /// An interpolation after a `-` or `--` it may follow.
    fn less_ident_interpolation(&mut self) -> Parsed {
        let mark = self.mark();
        if self.accept_delim("-") {
            if !self.has_whitespace() {
                self.accept_delim("-");
            }
            if self.has_whitespace() {
                self.restore_at_mark(mark);
                return None;
            }
        }
        self.less_interpolation()
    }

    fn less_interpolation(&mut self) -> Parsed {
        let mark = self.mark();
        if !self.peek_delim("@") && !self.peek_delim("$") {
            return None;
        }
        let node = self.create(NodeType::Interpolation);
        self.consume_token();
        if self.has_whitespace() || !self.accept(TokenType::CurlyL) {
            self.restore_at_mark(mark);
            return None;
        }
        let identifier = self.parse_ident();
        if !self.add(node, identifier) {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        if !self.accept(TokenType::CurlyR) {
            return Some(self.finish_error(node, ParseError::RightCurlyExpected));
        }
        Some(self.finish(node))
    }
}
