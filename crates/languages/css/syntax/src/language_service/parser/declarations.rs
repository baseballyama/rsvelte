//! Declarations, and the values of custom properties.

use super::{Body, NONE, Parsed, Parser};
use crate::language_service::scanner::{Dialect, TokenType};
use crate::language_service::tree::{NodeId, NodeType, ParseError};

impl Parser<'_> {
    pub(super) fn parse_declaration(
        &mut self,
        stop: Option<&[TokenType]>,
        standalone: bool,
    ) -> Parsed {
        if self.dialect == Dialect::Scss {
            return self.scss_declaration(stop);
        }
        if let Some(custom) = self.try_parse_custom_property_declaration(stop, standalone) {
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
        let value = self.parse_expression(false);
        if !self.tree.set(node, value, None) {
            return Some(self.finish_error(node, ParseError::PropertyValueExpected));
        }
        let prio = self.parse_prio();
        self.add(node, prio);
        if self.peek(TokenType::SemiColon) {
            self.tree.get_mut(node).semicolon = Some(self.token.offset);
        }
        Some(self.finish(node))
    }

    pub(super) fn try_parse_custom_property_declaration(
        &mut self,
        stop: Option<&[TokenType]>,
        standalone: bool,
    ) -> Parsed {
        if !(self.peek(TokenType::Ident) && self.text().starts_with("--")) {
            return None;
        }
        let node = self.create(NodeType::CustomPropertyDeclaration);
        let property = self.parse_property();
        if !self.tree.set(node, property, None) {
            return None;
        }
        if !self.accept(TokenType::Colon) {
            if standalone {
                return Some(self.finish(node));
            }
            return Some(self.finish_resync(
                node,
                ParseError::ColonExpected,
                &[TokenType::Colon],
                NONE,
            ));
        }
        if let Some(prev) = self.prev {
            self.tree.get_mut(node).colon = Some(prev.offset);
        }
        let mark = self.mark();
        if self.peek(TokenType::CurlyL) {
            let set = self.create(NodeType::CustomPropertySet);
            let declarations = self.parse_declarations(Body::RuleSet);
            if let Some(declarations) = declarations
                && self.tree.set(set, Some(declarations), None)
                && !self.tree.is_erroneous(declarations, true)
            {
                let prio = self.parse_prio();
                self.add(set, prio);
                if self.peek(TokenType::SemiColon) {
                    self.finish(set);
                    self.tree.set(node, Some(set), None);
                    self.tree.get_mut(node).semicolon = Some(self.token.offset);
                    return Some(self.finish(node));
                }
            }
            self.restore_at_mark(mark);
        }
        let expression = self.parse_expression(false);
        if let Some(expression) = expression
            && !self.tree.is_erroneous(expression, true)
        {
            self.parse_prio();
            let stops = [
                stop.unwrap_or(NONE),
                &[TokenType::SemiColon, TokenType::Eof],
            ]
            .concat();
            if self.peek_one(&stops) {
                self.tree.set(node, Some(expression), None);
                if self.peek(TokenType::SemiColon) {
                    self.tree.get_mut(node).semicolon = Some(self.token.offset);
                }
                return Some(self.finish(node));
            }
        }
        self.restore_at_mark(mark);
        let value = self.parse_custom_property_value(stop.unwrap_or(&[TokenType::CurlyR]));
        self.add(node, Some(value));
        let prio = self.parse_prio();
        self.add(node, prio);
        let colon = self.tree.get(node).colon;
        if colon.is_some_and(|colon| self.token.offset == colon + 1) {
            return Some(self.finish_error(node, ParseError::PropertyValueExpected));
        }
        Some(self.finish(node))
    }

    fn parse_custom_property_value(&mut self, stop: &[TokenType]) -> NodeId {
        let node = self.create(NodeType::Undefined);
        let (mut curly, mut parens, mut brackets) = (0_i32, 0_i32, 0_i32);
        loop {
            let top = curly == 0 && parens == 0 && brackets == 0;
            match self.token.kind {
                TokenType::SemiColon | TokenType::Exclamation if top => break,
                TokenType::CurlyL => curly += 1,
                TokenType::CurlyR => {
                    curly -= 1;
                    if curly < 0 {
                        if self.peek_one(stop) && parens == 0 && brackets == 0 {
                            break;
                        }
                        return self.finish_error(node, ParseError::LeftCurlyExpected);
                    }
                }
                TokenType::ParenthesisL => parens += 1,
                TokenType::ParenthesisR => {
                    parens -= 1;
                    if parens < 0 {
                        if self.peek_one(stop) && brackets == 0 && curly == 0 {
                            break;
                        }
                        return self.finish_error(node, ParseError::LeftParenthesisExpected);
                    }
                }
                TokenType::BracketL => brackets += 1,
                TokenType::BracketR => {
                    brackets -= 1;
                    if brackets < 0 {
                        return self.finish_error(node, ParseError::LeftSquareBracketExpected);
                    }
                }
                TokenType::BadString => break,
                TokenType::Eof => {
                    let error = if brackets > 0 {
                        ParseError::RightSquareBracketExpected
                    } else if parens > 0 {
                        ParseError::RightParenthesisExpected
                    } else {
                        ParseError::RightCurlyExpected
                    };
                    return self.finish_error(node, error);
                }
                _ => {}
            }
            self.consume_token();
        }
        self.finish(node)
    }

    pub(super) fn try_to_parse_declaration(&mut self, stop: Option<&[TokenType]>) -> Parsed {
        let mark = self.mark();
        if self.parse_property().is_some() && self.accept(TokenType::Colon) {
            self.restore_at_mark(mark);
            return self.parse_declaration(stop, false);
        }
        self.restore_at_mark(mark);
        None
    }

    pub(super) fn parse_property(&mut self) -> Parsed {
        let node = self.create(NodeType::Property);
        let mark = self.mark();
        if (self.accept_delim("*") || self.accept_delim("_")) && self.has_whitespace() {
            self.restore_at_mark(mark);
            return None;
        }
        let identifier = self.parse_property_identifier();
        if self.tree.set(node, identifier, None) {
            return Some(self.finish(node));
        }
        None
    }

    fn parse_property_identifier(&mut self) -> Parsed {
        if self.dialect == Dialect::Less {
            return self.less_property_identifier(false);
        }
        self.parse_ident()
    }
}
