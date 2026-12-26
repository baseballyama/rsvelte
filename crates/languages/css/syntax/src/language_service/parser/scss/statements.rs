//! The statements SCSS adds: `@debug`, control flow, functions, mixins and modules.

use super::super::{Body, NONE, Parsed, Parser};
use crate::language_service::scanner::TokenType;
use crate::language_service::tree::{NodeId, NodeType, ParseError};

impl Parser<'_> {
    pub(in super::super) fn scss_warn_and_debug(&mut self) -> Parsed {
        if !self.peek_keyword("@debug")
            && !self.peek_keyword("@warn")
            && !self.peek_keyword("@error")
        {
            return None;
        }
        let node = self.create(NodeType::Debug);
        self.consume_token();
        let expression = self.parse_expression(false);
        self.add(node, expression);
        Some(self.finish(node))
    }

    /// `@if`, `@for`, `@each` or `@while`, whose bodies read as `body` reads.
    pub(in super::super) fn scss_control_statement(&mut self, body: Body) -> Parsed {
        if !self.peek(TokenType::AtKeyword) {
            return None;
        }
        if self.peek_keyword("@if") {
            return Some(self.scss_if_statement(body));
        }
        self.scss_for_statement(body)
            .or_else(|| self.scss_each_statement(body))
            .or_else(|| self.scss_while_statement(body))
    }

    fn scss_if_statement(&mut self, body: Body) -> NodeId {
        let node = self.create(NodeType::If);
        self.consume_token();
        let expression = self.parse_expression(true);
        if !self.tree.set(node, expression, Some(0)) {
            return self.finish_error(node, ParseError::ExpressionExpected);
        }
        self.parse_body(node, body);
        if self.accept_keyword("@else") {
            if self.peek_ident("if") {
                let clause = self.scss_if_statement(body);
                self.tree.set(node, Some(clause), None);
            } else if self.peek(TokenType::CurlyL) {
                let clause = self.create(NodeType::Else);
                self.parse_body(clause, body);
                self.tree.set(node, Some(clause), None);
            }
        }
        self.finish(node)
    }

    fn scss_for_statement(&mut self, body: Body) -> Parsed {
        if !self.peek_keyword("@for") {
            return None;
        }
        let node = self.create(NodeType::For);
        self.consume_token();
        let resync = &[TokenType::CurlyR];
        let variable = self.scss_variable();
        if !self.tree.set(node, variable, Some(0)) {
            return Some(self.finish_resync(node, ParseError::VariableNameExpected, resync, NONE));
        }
        if !self.accept_ident("from") {
            return Some(self.finish_resync(node, ParseError::FromExpected, resync, NONE));
        }
        let from = self.parse_binary_expression(None, None);
        if !self.add(node, from) {
            return Some(self.finish_resync(node, ParseError::ExpressionExpected, resync, NONE));
        }
        if !self.accept_ident("to") && !self.accept_ident("through") {
            return Some(self.finish_resync(node, ParseError::ThroughOrToExpected, resync, NONE));
        }
        let to = self.parse_binary_expression(None, None);
        if !self.add(node, to) {
            return Some(self.finish_resync(node, ParseError::ExpressionExpected, resync, NONE));
        }
        Some(self.parse_body(node, body))
    }

    fn scss_each_statement(&mut self, body: Body) -> Parsed {
        if !self.peek_keyword("@each") {
            return None;
        }
        let node = self.create(NodeType::Each);
        self.consume_token();
        let resync = &[TokenType::CurlyR];
        let variables = self.tree.list(node);
        let variable = self.scss_variable();
        if !self.add(variables, variable) {
            return Some(self.finish_resync(node, ParseError::VariableNameExpected, resync, NONE));
        }
        while self.accept(TokenType::Comma) {
            let variable = self.scss_variable();
            if !self.add(variables, variable) {
                return Some(self.finish_resync(
                    node,
                    ParseError::VariableNameExpected,
                    resync,
                    NONE,
                ));
            }
        }
        if !self.accept_ident("in") {
            return Some(self.finish_resync(node, ParseError::InExpected, resync, NONE));
        }
        let list = self.parse_expression(false);
        if !self.add(node, list) {
            return Some(self.finish_resync(node, ParseError::ExpressionExpected, resync, NONE));
        }
        Some(self.parse_body(node, body))
    }

    fn scss_while_statement(&mut self, body: Body) -> Parsed {
        if !self.peek_keyword("@while") {
            return None;
        }
        let node = self.create(NodeType::While);
        self.consume_token();
        let condition = self.parse_binary_expression(None, None);
        if !self.add(node, condition) {
            return Some(self.finish_resync(
                node,
                ParseError::ExpressionExpected,
                &[TokenType::CurlyR],
                NONE,
            ));
        }
        Some(self.parse_body(node, body))
    }

    pub(in super::super) fn scss_function_body_declaration(&mut self) -> Parsed {
        self.scss_variable_declaration()
            .or_else(|| self.scss_return_statement())
            .or_else(|| self.scss_warn_and_debug())
            .or_else(|| self.scss_control_statement(Body::Function))
    }

    pub(in super::super) fn scss_function_declaration(&mut self) -> Parsed {
        if !self.peek_keyword("@function") {
            return None;
        }
        let node = self.create(NodeType::FunctionDeclaration);
        self.consume_token();
        let resync = &[TokenType::CurlyR];
        let identifier = self.parse_ident();
        if !self.tree.set(node, identifier, Some(0)) {
            return Some(self.finish_resync(node, ParseError::IdentifierExpected, resync, NONE));
        }
        if !self.accept(TokenType::ParenthesisL) {
            return Some(self.finish_resync(
                node,
                ParseError::LeftParenthesisExpected,
                resync,
                NONE,
            ));
        }
        let parameters = self.tree.list(node);
        if !self.parse_comma_list(parameters, Self::scss_parameter_declaration) {
            return Some(self.finish_error(node, ParseError::VariableNameExpected));
        }
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_resync(
                node,
                ParseError::RightParenthesisExpected,
                resync,
                NONE,
            ));
        }
        Some(self.parse_body(node, Body::Function))
    }

    fn scss_return_statement(&mut self) -> Parsed {
        if !self.peek_keyword("@return") {
            return None;
        }
        let node = self.create(NodeType::ReturnStatement);
        self.consume_token();
        let expression = self.parse_expression(false);
        if !self.add(node, expression) {
            return Some(self.finish_error(node, ParseError::ExpressionExpected));
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn scss_mixin_declaration(&mut self) -> Parsed {
        if !self.peek_keyword("@mixin") {
            return None;
        }
        let node = self.create(NodeType::MixinDeclaration);
        self.consume_token();
        let resync = &[TokenType::CurlyR];
        let identifier = self.parse_ident();
        if !self.tree.set(node, identifier, Some(0)) {
            return Some(self.finish_resync(node, ParseError::IdentifierExpected, resync, NONE));
        }
        if self.accept(TokenType::ParenthesisL) {
            let parameters = self.tree.list(node);
            if !self.parse_comma_list(parameters, Self::scss_parameter_declaration) {
                return Some(self.finish_error(node, ParseError::VariableNameExpected));
            }
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    resync,
                    NONE,
                ));
            }
        }
        Some(self.parse_body(node, Body::RuleSet))
    }

    fn scss_parameter_declaration(&mut self) -> Parsed {
        let node = self.create(NodeType::FunctionParameter);
        let identifier = self.scss_variable();
        if !self.tree.set(node, identifier, Some(0)) {
            return None;
        }
        self.accept(TokenType::Ellipsis);
        if self.accept(TokenType::Colon) {
            let value = self.parse_expression(true);
            if !self.tree.set(node, value, Some(0)) {
                return Some(self.finish_resync(
                    node,
                    ParseError::VariableValueExpected,
                    NONE,
                    &[TokenType::Comma, TokenType::ParenthesisR],
                ));
            }
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn scss_mixin_content(&mut self) -> Parsed {
        if !self.peek_keyword("@content") {
            return None;
        }
        let node = self.create(NodeType::MixinContentReference);
        self.consume_token();
        if self.accept(TokenType::ParenthesisL) {
            let arguments = self.tree.list(node);
            if !self.parse_comma_list(arguments, Self::parse_function_argument) {
                return Some(self.finish_error(node, ParseError::ExpressionExpected));
            }
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
            }
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn scss_mixin_reference(&mut self) -> Parsed {
        if !self.peek_keyword("@include") {
            return None;
        }
        let node = self.create(NodeType::MixinReference);
        self.consume_token();
        let resync = &[TokenType::CurlyR];
        let first = self.parse_ident();
        if !self.tree.set(node, first, Some(0)) {
            return Some(self.finish_resync(node, ParseError::IdentifierExpected, resync, NONE));
        }
        if !self.has_whitespace() && self.accept_delim(".") && !self.has_whitespace() {
            let Some(second) = self.parse_ident() else {
                return Some(self.finish_resync(
                    node,
                    ParseError::IdentifierExpected,
                    resync,
                    NONE,
                ));
            };
            let module = self.create(NodeType::Module);
            self.tree.set(module, first, Some(0));
            self.tree.set(node, Some(second), Some(0));
            self.add(node, Some(module));
        }
        if self.accept(TokenType::ParenthesisL) {
            let arguments = self.tree.list(node);
            if !self.parse_comma_list(arguments, Self::parse_function_argument) {
                return Some(self.finish_error(node, ParseError::ExpressionExpected));
            }
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
            }
        }
        if self.peek_ident("using") || self.peek(TokenType::CurlyL) {
            let content = self.scss_mixin_content_declaration();
            self.tree.set(node, Some(content), None);
        }
        Some(self.finish(node))
    }

    fn scss_mixin_content_declaration(&mut self) -> NodeId {
        let node = self.create(NodeType::MixinContentDeclaration);
        if self.accept_ident("using") {
            let resync = &[TokenType::CurlyL];
            if !self.accept(TokenType::ParenthesisL) {
                return self.finish_resync(node, ParseError::LeftParenthesisExpected, resync, NONE);
            }
            let parameters = self.tree.list(node);
            if !self.parse_comma_list(parameters, Self::scss_parameter_declaration) {
                return self.finish_error(node, ParseError::VariableNameExpected);
            }
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    resync,
                    NONE,
                );
            }
        }
        if self.peek(TokenType::CurlyL) {
            self.parse_body(node, Body::KeyframeOrRuleSet);
        }
        self.finish(node)
    }

    pub(in super::super) fn scss_use(&mut self) -> Parsed {
        if !self.peek_keyword("@use") {
            return None;
        }
        let node = self.create(NodeType::Use);
        self.consume_token();
        let url = self.parse_string_literal();
        if !self.add(node, url) {
            return Some(self.finish_error(node, ParseError::StringLiteralExpected));
        }
        if !self.peek(TokenType::SemiColon) && !self.peek(TokenType::Eof) {
            // Upstream's `/as|with/` is not anchored.
            let keyword = self.peek(TokenType::Ident) && {
                let text = self.text();
                text.contains("as") || text.contains("with")
            };
            if !keyword {
                return Some(self.finish_error(node, ParseError::UnknownKeyword));
            }
            if self.accept_ident("as") {
                let name = self.parse_ident();
                if !self.tree.set(node, name, Some(0)) && !self.accept_delim("*") {
                    return Some(self.finish_error(node, ParseError::IdentifierOrWildcardExpected));
                }
            }
            if self.accept_ident("with") {
                let config = self.scss_module_config();
                if !self.tree.set(node, config, None) {
                    return Some(self.finish_resync(
                        node,
                        ParseError::LeftParenthesisExpected,
                        &[TokenType::ParenthesisR],
                        NONE,
                    ));
                }
            }
        }
        if !self.accept(TokenType::SemiColon) && !self.accept(TokenType::Eof) {
            return Some(self.finish_error(node, ParseError::SemiColonExpected));
        }
        Some(self.finish(node))
    }

    fn scss_module_config(&mut self) -> Parsed {
        let node = self.create(NodeType::ModuleConfig);
        if !self.accept(TokenType::ParenthesisL) {
            return None;
        }
        let declaration = self.scss_module_config_declaration();
        if !self.add(node, declaration) {
            return Some(self.finish_error(node, ParseError::VariableNameExpected));
        }
        while self.accept(TokenType::Comma) {
            if self.peek(TokenType::ParenthesisR) {
                break;
            }
            let declaration = self.scss_module_config_declaration();
            if !self.add(node, declaration) {
                return Some(self.finish_error(node, ParseError::VariableNameExpected));
            }
        }
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }

    fn scss_module_config_declaration(&mut self) -> Parsed {
        let node = self.create(NodeType::ModuleConfiguration);
        let variable = self.scss_variable();
        if !self.tree.set(node, variable, Some(0)) {
            return None;
        }
        if !self.accept(TokenType::Colon) || {
            let value = self.parse_expression(true);
            !self.tree.set(node, value, Some(0))
        } {
            return Some(self.finish_resync(
                node,
                ParseError::VariableValueExpected,
                NONE,
                &[TokenType::Comma, TokenType::ParenthesisR],
            ));
        }
        if self.accept(TokenType::Exclamation)
            && (self.has_whitespace() || !self.accept_ident("default"))
        {
            return Some(self.finish_error(node, ParseError::UnknownKeyword));
        }
        Some(self.finish(node))
    }

    pub(in super::super) fn scss_forward(&mut self) -> Parsed {
        if !self.peek_keyword("@forward") {
            return None;
        }
        let node = self.create(NodeType::Forward);
        self.consume_token();
        let url = self.parse_string_literal();
        if !self.add(node, url) {
            return Some(self.finish_error(node, ParseError::StringLiteralExpected));
        }
        if self.accept_ident("as") {
            let prefix = self.parse_ident();
            if !self.tree.set(node, prefix, Some(0)) {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
            if self.has_whitespace() || !self.accept_delim("*") {
                return Some(self.finish_error(node, ParseError::WildcardExpected));
            }
        }
        if self.accept_ident("with") {
            let config = self.scss_module_config();
            if !self.tree.set(node, config, None) {
                return Some(self.finish_resync(
                    node,
                    ParseError::LeftParenthesisExpected,
                    &[TokenType::ParenthesisR],
                    NONE,
                ));
            }
        } else if self.peek_ident("hide") || self.peek_ident("show") {
            let visibility = self.scss_forward_visibility();
            if !self.add(node, visibility) {
                return Some(self.finish_error(node, ParseError::IdentifierOrVariableExpected));
            }
        }
        if !self.accept(TokenType::SemiColon) && !self.accept(TokenType::Eof) {
            return Some(self.finish_error(node, ParseError::SemiColonExpected));
        }
        Some(self.finish(node))
    }

    fn scss_forward_visibility(&mut self) -> Parsed {
        let node = self.create(NodeType::ForwardVisibility);
        let keyword = self.parse_ident();
        self.tree.set(node, keyword, Some(0));
        while let Some(member) = self.scss_variable().or_else(|| self.parse_ident())
            && self.add(node, Some(member))
        {
            self.accept(TokenType::Comma);
        }
        (self.tree.get(node).children.len() > 1).then_some(node)
    }
}
