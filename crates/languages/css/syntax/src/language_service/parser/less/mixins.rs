//! Less's mixins, guards, extends and functions.

use super::super::{Body, NONE, Parsed, Parser};
use crate::language_service::scanner::TokenType;
use crate::language_service::tree::{NodeId, NodeType, ParseError};

impl Parser<'_> {
    pub(in super::super) fn less_try_mixin_declaration(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::MixinDeclaration);
        let identifier = self.less_mixin_declaration_identifier();
        if !self.tree.set(node, identifier, Some(0)) || !self.accept(TokenType::ParenthesisL) {
            self.restore_at_mark(mark);
            return None;
        }
        if !self.less_mixin_parameters(node) {
            self.restore_at_mark(mark);
            return None;
        }
        let guard = self.less_guard();
        self.tree.set(node, guard, None);
        if !self.peek(TokenType::CurlyL) {
            self.restore_at_mark(mark);
            return None;
        }
        Some(self.parse_body(node, Body::Mixin))
    }

    fn less_mixin_declaration_identifier(&mut self) -> Parsed {
        let identifier = if self.peek_delim("#") || self.peek_delim(".") {
            let identifier = self.create(NodeType::Identifier);
            self.consume_token();
            if self.has_whitespace() {
                return None;
            }
            let name = self.parse_ident();
            if !self.add(identifier, name) {
                return None;
            }
            identifier
        } else if self.peek(TokenType::Hash) {
            let identifier = self.create(NodeType::Identifier);
            self.consume_token();
            identifier
        } else {
            return None;
        };
        Some(self.finish(identifier))
    }

    /// `_parsePseudo`'s `:extend(…)`, or none and the parser where it was.
    pub(in super::super) fn less_pseudo_extend(&mut self) -> Parsed {
        if !self.peek(TokenType::Colon) {
            return None;
        }
        let mark = self.mark();
        let node = self.create(NodeType::ExtendsReference);
        self.consume_token();
        if self.accept_ident("extend") {
            return Some(self.less_complete_extends(node));
        }
        self.restore_at_mark(mark);
        None
    }

    pub(in super::super) fn less_extend(&mut self) -> Parsed {
        if !self.peek_delim("&") {
            return None;
        }
        let mark = self.mark();
        let node = self.create(NodeType::ExtendsReference);
        self.consume_token();
        if self.has_whitespace() || !self.accept(TokenType::Colon) || !self.accept_ident("extend") {
            self.restore_at_mark(mark);
            return None;
        }
        Some(self.less_complete_extends(node))
    }

    fn less_complete_extends(&mut self, node: NodeId) -> NodeId {
        if !self.accept(TokenType::ParenthesisL) {
            return self.finish_error(node, ParseError::LeftParenthesisExpected);
        }
        let selectors = self.tree.list(node);
        let selector = self.parse_selector(true);
        if !self.add(selectors, selector) {
            return self.finish_error(node, ParseError::SelectorExpected);
        }
        while self.accept(TokenType::Comma) {
            let selector = self.parse_selector(true);
            if !self.add(selectors, selector) {
                return self.finish_error(node, ParseError::SelectorExpected);
            }
        }
        if !self.accept(TokenType::ParenthesisR) {
            return self.finish_error(node, ParseError::RightParenthesisExpected);
        }
        self.finish(node)
    }

    pub(in super::super) fn less_detached_rule_set_mixin(&mut self) -> Parsed {
        if !self.peek(TokenType::AtKeyword) {
            return None;
        }
        let mark = self.mark();
        let node = self.create(NodeType::MixinReference);
        let variable = self.less_variable(true, false);
        if self.add(node, variable)
            && (self.has_whitespace() || !self.accept(TokenType::ParenthesisL))
        {
            self.restore_at_mark(mark);
            return None;
        }
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn less_try_mixin_reference(&mut self, at_root: bool) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::MixinReference);
        let mut identifier = self.less_mixin_declaration_identifier();
        let mut namespaces = None;
        while let Some(current) = identifier {
            self.accept_delim(">");
            let Some(next) = self.less_mixin_declaration_identifier() else {
                break;
            };
            let list = *namespaces.get_or_insert_with(|| self.tree.list(node));
            self.add(list, Some(current));
            identifier = Some(next);
        }
        if !self.tree.set(node, identifier, Some(0)) {
            self.restore_at_mark(mark);
            return None;
        }
        let mut arguments = false;
        if self.accept(TokenType::ParenthesisL) {
            arguments = true;
            if !self.less_mixin_arguments(node) {
                return Some(self.finish_error(node, ParseError::ExpressionExpected));
            }
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
            }
        }
        if self.peek(TokenType::BracketL) {
            if !at_root {
                self.less_add_lookup_children(node);
            }
        } else {
            let prio = self.parse_prio();
            self.add(node, prio);
        }
        if !arguments
            && !self.peek(TokenType::SemiColon)
            && !self.peek(TokenType::CurlyR)
            && !self.peek(TokenType::Eof)
        {
            self.restore_at_mark(mark);
            return None;
        }
        Some(self.finish(node))
    }

    /// The arguments of a mixin or function, separated by `,` or `;`: false when one after a
    /// separator is missing.
    fn less_mixin_arguments(&mut self, node: NodeId) -> bool {
        let arguments = self.tree.list(node);
        let first = self.less_mixin_argument();
        if self.add(arguments, first) {
            while self.accept(TokenType::Comma) || self.accept(TokenType::SemiColon) {
                if self.peek(TokenType::ParenthesisR) {
                    break;
                }
                let next = self.less_mixin_argument();
                if !self.add(arguments, next) {
                    return false;
                }
            }
        }
        true
    }

    fn less_mixin_argument(&mut self) -> Parsed {
        let node = self.create(NodeType::FunctionArgument);
        let mark = self.mark();
        if let Some(argument) = self.less_variable(false, false) {
            if self.accept(TokenType::Colon) {
                self.tree.set(node, Some(argument), Some(0));
            } else {
                self.restore_at_mark(mark);
            }
        }
        let value = self
            .less_detached_rule_set()
            .or_else(|| self.parse_expression(true));
        if self.tree.set(node, value, Some(0)) {
            return Some(self.finish(node));
        }
        self.restore_at_mark(mark);
        None
    }

    pub(in super::super) fn less_mixin_parameter(&mut self) -> Parsed {
        let node = self.create(NodeType::FunctionParameter);
        if self.peek_keyword("@rest") {
            let rest = self.create(NodeType::Undefined);
            self.consume_token();
            if !self.accept(TokenType::Ellipsis) {
                return Some(self.finish_resync(
                    node,
                    ParseError::DotExpected,
                    NONE,
                    &[TokenType::Comma, TokenType::ParenthesisR],
                ));
            }
            let rest = self.finish(rest);
            self.tree.set(node, Some(rest), Some(0));
            return Some(self.finish(node));
        }
        if self.peek(TokenType::Ellipsis) {
            let varargs = self.create(NodeType::Undefined);
            self.consume_token();
            let varargs = self.finish(varargs);
            self.tree.set(node, Some(varargs), Some(0));
            return Some(self.finish(node));
        }
        let mut content = false;
        let variable = self.less_variable(false, false);
        if self.tree.set(node, variable, Some(0)) {
            self.accept(TokenType::Colon);
            content = true;
        }
        let value = self
            .less_detached_rule_set()
            .or_else(|| self.parse_expression(true));
        if !self.tree.set(node, value, Some(0)) && !content {
            return None;
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn less_guard(&mut self) -> Parsed {
        if !self.peek_ident("when") {
            return None;
        }
        let node = self.create(NodeType::Undefined);
        self.consume_token();
        let conditions = self.tree.list(node);
        let condition = self.less_guard_condition();
        if !self.add(conditions, condition) {
            return Some(self.finish_error(node, ParseError::ConditionExpected));
        }
        while self.accept_ident("and") || self.accept(TokenType::Comma) {
            let condition = self.less_guard_condition();
            if !self.add(conditions, condition) {
                return Some(self.finish_error(node, ParseError::ConditionExpected));
            }
        }
        Some(self.finish(node))
    }

    fn less_guard_condition(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        let negated = self.accept_ident("not");
        if !self.accept(TokenType::ParenthesisL) {
            if negated {
                return Some(self.finish_error(node, ParseError::LeftParenthesisExpected));
            }
            return None;
        }
        let expression = self.parse_expression(false);
        self.add(node, expression);
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn less_function(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::Function);
        let identifier = self.parse_function_identifier();
        if !self.tree.set(node, identifier, Some(0)) {
            return None;
        }
        if self.has_whitespace() || !self.accept(TokenType::ParenthesisL) {
            self.restore_at_mark(mark);
            return None;
        }
        if !self.less_mixin_arguments(node) {
            return Some(self.finish_error(node, ParseError::ExpressionExpected));
        }
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }
}
