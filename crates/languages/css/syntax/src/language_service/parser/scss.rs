//! `SCSSParser`: the methods it overrides, and the statements it adds in `scss/`.

use super::{Body, NONE, Parsed, Parser, starts_with_word_char};
use crate::language_service::scanner::TokenType;
use crate::language_service::tree::{NodeId, NodeType, ParseError};

mod statements;

impl Parser<'_> {
    pub(super) fn scss_stylesheet_statement(&mut self, nested: bool) -> Parsed {
        if self.peek(TokenType::AtKeyword) {
            return self
                .scss_warn_and_debug()
                .or_else(|| self.scss_control_statement(Body::RuleSet))
                .or_else(|| self.scss_mixin_declaration())
                .or_else(|| self.scss_mixin_content())
                .or_else(|| self.scss_mixin_reference())
                .or_else(|| self.scss_function_declaration())
                .or_else(|| self.scss_forward())
                .or_else(|| self.scss_use())
                .or_else(|| self.parse_ruleset(nested))
                .or_else(|| self.parse_stylesheet_at_statement(nested));
        }
        self.parse_ruleset(true)
            .or_else(|| self.scss_variable_declaration())
    }

    pub(super) fn scss_import(&mut self) -> Parsed {
        if !self.peek_keyword("@import") {
            return None;
        }
        let node = self.create(NodeType::Import);
        self.consume_token();
        if !self.add_uri_or_string(node) {
            return Some(self.finish_error(node, ParseError::UriOrStringExpected));
        }
        while self.accept(TokenType::Comma) {
            if !self.add_uri_or_string(node) {
                return Some(self.finish_error(node, ParseError::UriOrStringExpected));
            }
        }
        Some(self.complete_parse_import(node))
    }

    /// `_parseVariableDeclaration` with its default `panic`, which resyncs to the end.
    pub(super) fn scss_variable_declaration(&mut self) -> Parsed {
        if !self.peek(TokenType::VariableName) {
            return None;
        }
        let node = self.create(NodeType::VariableDeclaration);
        let variable = self.scss_variable();
        if !self.tree.set(node, variable, None) {
            return None;
        }
        if !self.accept(TokenType::Colon) {
            return Some(self.finish_error(node, ParseError::ColonExpected));
        }
        if let Some(prev) = self.prev {
            self.tree.get_mut(node).colon = Some(prev.offset);
        }
        let value = self.parse_expression(false);
        if !self.tree.set(node, value, None) {
            return Some(self.finish_resync(node, ParseError::VariableValueExpected, NONE, NONE));
        }
        while self.peek(TokenType::Exclamation) {
            let prio = self.try_parse_prio();
            if !self.add(node, prio) {
                self.consume_token();
                if !(self.peek(TokenType::Ident) && matches!(&*self.text(), "default" | "global")) {
                    return Some(self.finish_error(node, ParseError::UnknownKeyword));
                }
                self.consume_token();
            }
        }
        if self.peek(TokenType::SemiColon) {
            self.tree.get_mut(node).semicolon = Some(self.token.offset);
        }
        Some(self.finish(node))
    }

    pub(super) fn scss_keyframe_selector(&mut self) -> Parsed {
        self.try_parse_keyframe_selector()
            .or_else(|| self.scss_control_statement(Body::KeyframeSelector))
            .or_else(|| self.scss_warn_and_debug())
            .or_else(|| self.scss_mixin_reference())
            .or_else(|| self.scss_function_declaration())
            .or_else(|| self.scss_variable_declaration())
            .or_else(|| self.scss_mixin_content())
    }

    pub(super) fn scss_variable(&mut self) -> Parsed {
        if !self.peek(TokenType::VariableName) {
            return None;
        }
        let node = self.create(NodeType::VariableName);
        self.consume_token();
        Some(node)
    }

    pub(super) fn scss_module_member(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::Module);
        let identifier = self.parse_ident();
        if !self.tree.set(node, identifier, Some(0)) {
            return None;
        }
        if self.has_whitespace() || !self.accept_delim(".") || self.has_whitespace() {
            self.restore_at_mark(mark);
            return None;
        }
        let member = self.scss_variable().or_else(|| self.parse_function());
        if !self.add(node, member) {
            return Some(self.finish_error(node, ParseError::IdentifierOrVariableExpected));
        }
        Some(node)
    }

    pub(super) fn scss_ident(&mut self) -> Parsed {
        if !self.peek(TokenType::Ident)
            && !self.peek(TokenType::InterpolationFunction)
            && !self.peek_delim("-")
        {
            return None;
        }
        let node = self.create(NodeType::Identifier);
        let mut content = false;
        while self.accept(TokenType::Ident)
            || {
                let interpolation = self.scss_ident_interpolation();
                self.add(node, interpolation)
            }
            || (content && self.accept_matching(starts_with_word_char))
        {
            content = true;
            if self.has_whitespace() {
                break;
            }
        }
        content.then(|| self.finish(node))
    }

    /// An interpolation in an identifier, after a `-` or `--` it may follow.
    fn scss_ident_interpolation(&mut self) -> Parsed {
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
        self.scss_interpolation()
    }

    pub(super) fn scss_interpolation(&mut self) -> Parsed {
        if !self.peek(TokenType::InterpolationFunction) {
            return None;
        }
        let node = self.create(NodeType::Interpolation);
        self.consume_token();
        let expression = self.parse_expression(false);
        if !self.add(node, expression) && self.parse_nesting_selector().is_none() {
            if self.accept(TokenType::CurlyR) {
                return Some(self.finish(node));
            }
            return Some(self.finish_error(node, ParseError::ExpressionExpected));
        }
        if !self.accept(TokenType::CurlyR) {
            return Some(self.finish_error(node, ParseError::RightCurlyExpected));
        }
        Some(self.finish(node))
    }

    pub(super) fn scss_operator(&mut self) -> Parsed {
        let operator = self.peek_one(&[
            TokenType::EqualsOperator,
            TokenType::NotEqualsOperator,
            TokenType::GreaterEqualsOperator,
            TokenType::SmallerEqualsOperator,
        ]) || self.peek_delim(">")
            || self.peek_delim("<")
            || self.peek_ident("and")
            || self.peek_ident("or")
            || self.peek_delim("%");
        if !operator {
            return None;
        }
        let node = self.create(NodeType::Operator);
        self.consume_token();
        Some(self.finish(node))
    }

    pub(super) fn scss_rule_set_declaration(&mut self) -> Parsed {
        if self.peek(TokenType::AtKeyword) {
            return self
                .parse_keyframe()
                .or_else(|| self.parse_import())
                .or_else(|| self.parse_media(true))
                .or_else(|| self.parse_font_face())
                .or_else(|| self.scss_warn_and_debug())
                .or_else(|| self.scss_control_statement(Body::RuleSet))
                .or_else(|| self.scss_function_declaration())
                .or_else(|| self.scss_extends())
                .or_else(|| self.scss_mixin_reference())
                .or_else(|| self.scss_mixin_content())
                .or_else(|| self.scss_mixin_declaration())
                .or_else(|| self.parse_ruleset(true))
                .or_else(|| self.parse_supports(true))
                .or_else(|| self.parse_layer(false))
                .or_else(|| self.parse_property_at_rule())
                .or_else(|| self.parse_container(true))
                .or_else(|| self.parse_rule_set_declaration_at_statement());
        }
        self.scss_variable_declaration()
            .or_else(|| self.try_parse_ruleset(true))
            .or_else(|| self.parse_declaration(None, false))
    }

    pub(super) fn scss_declaration(&mut self, stop: Option<&[TokenType]>) -> Parsed {
        if let Some(custom) = self.try_parse_custom_property_declaration(stop, false) {
            return Some(custom);
        }
        let node = self.create(NodeType::Declaration);
        let property = self.parse_property();
        if !self.tree.set(node, property, None) {
            return None;
        }
        if !self.accept(TokenType::Colon) {
            return Some(self.finish_resync(
                node,
                ParseError::ColonExpected,
                &[TokenType::Colon],
                stop.unwrap_or(&[TokenType::SemiColon]),
            ));
        }
        if let Some(prev) = self.prev {
            self.tree.get_mut(node).colon = Some(prev.offset);
        }
        let mut content = false;
        let value = self.parse_expression(false);
        if self.tree.set(node, value, None) {
            content = true;
            let prio = self.parse_prio();
            self.add(node, prio);
        }
        if self.peek(TokenType::CurlyL) {
            let properties = self.create(NodeType::NestedProperties);
            let properties = self.parse_body(properties, Body::Declaration);
            self.tree.set(node, Some(properties), None);
        } else if !content {
            return Some(self.finish_error(node, ParseError::PropertyValueExpected));
        }
        if self.peek(TokenType::SemiColon) {
            self.tree.get_mut(node).semicolon = Some(self.token.offset);
        }
        Some(self.finish(node))
    }

    pub(super) fn scss_extends(&mut self) -> Parsed {
        if !self.peek_keyword("@extend") {
            return None;
        }
        let node = self.create(NodeType::ExtendsReference);
        self.consume_token();
        let selectors = self.tree.list(node);
        let selector = self.parse_simple_selector();
        if !self.add(selectors, selector) {
            return Some(self.finish_error(node, ParseError::SelectorExpected));
        }
        while self.accept(TokenType::Comma) {
            let selector = self.parse_simple_selector();
            self.add(selectors, selector);
        }
        if self.accept(TokenType::Exclamation) && !self.accept_ident("optional") {
            return Some(self.finish_error(node, ParseError::UnknownKeyword));
        }
        Some(self.finish(node))
    }

    pub(super) fn scss_selector_placeholder(&mut self) -> Parsed {
        if self.peek_delim("%") {
            let node = self.create(NodeType::SelectorPlaceholder);
            self.consume_token();
            self.parse_ident();
            return Some(self.finish(node));
        }
        if !self.peek_keyword("@at-root") {
            return None;
        }
        let node = self.create(NodeType::SelectorPlaceholder);
        self.consume_token();
        if self.accept(TokenType::ParenthesisL) {
            if !self.accept_ident("with") && !self.accept_ident("without") {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
            if !self.accept(TokenType::Colon) {
                return Some(self.finish_error(node, ParseError::ColonExpected));
            }
            let identifier = self.parse_ident();
            if !self.add(node, identifier) {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    &[TokenType::CurlyR],
                    NONE,
                ));
            }
        }
        Some(self.finish(node))
    }

    pub(super) fn scss_if_test(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        if !self.accept_ident("sass") {
            return None;
        }
        let stop = &[TokenType::CurlyL];
        if self.has_whitespace() || !self.accept(TokenType::ParenthesisL) {
            return Some(self.finish_resync(node, ParseError::LeftParenthesisExpected, NONE, stop));
        }
        let expression = self.parse_expression(false);
        self.add(node, expression);
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_resync(
                node,
                ParseError::RightParenthesisExpected,
                NONE,
                stop,
            ));
        }
        Some(self.finish(node))
    }

    pub(super) fn scss_function_argument(&mut self) -> Parsed {
        let node = self.create(NodeType::FunctionArgument);
        let mark = self.mark();
        if let Some(argument) = self.scss_variable() {
            if self.accept(TokenType::Colon) {
                self.tree.set(node, Some(argument), Some(0));
            } else if self.accept(TokenType::Ellipsis) {
                self.tree.set(node, Some(argument), Some(0));
                return Some(self.finish(node));
            } else {
                self.restore_at_mark(mark);
            }
        }
        let value = self.parse_expression(true);
        if self.tree.set(node, value, Some(0)) {
            self.accept(TokenType::Ellipsis);
            let prio = self.parse_prio();
            self.add(node, prio);
            return Some(self.finish(node));
        }
        let prio = self.try_parse_prio();
        if self.tree.set(node, prio, Some(0)) {
            return Some(self.finish(node));
        }
        None
    }

    pub(super) fn scss_list_element(&mut self) -> Parsed {
        let node = self.create(NodeType::ListEntry);
        let child = self.parse_binary_expression(None, None)?;
        if self.accept(TokenType::Colon) {
            self.tree.set(node, Some(child), Some(0));
            let value = self.parse_binary_expression(None, None);
            if !self.tree.set(node, value, Some(1)) {
                return Some(self.finish_error(node, ParseError::ExpressionExpected));
            }
        } else {
            self.tree.set(node, Some(child), Some(1));
        }
        Some(self.finish(node))
    }

    /// Upstream's `(a, b, …)` loop, `element` after `element` into `list`: false when one after a
    /// comma is missing.
    pub(super) fn parse_comma_list(
        &mut self,
        list: NodeId,
        element: fn(&mut Self) -> Parsed,
    ) -> bool {
        let first = element(self);
        if self.add(list, first) {
            while self.accept(TokenType::Comma) {
                if self.peek(TokenType::ParenthesisR) {
                    break;
                }
                let next = element(self);
                if !self.add(list, next) {
                    return false;
                }
            }
        }
        true
    }
}
