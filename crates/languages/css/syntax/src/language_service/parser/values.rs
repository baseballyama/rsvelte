//! Values: expressions, their terms and functions.

use super::{NONE, Parsed, Parser};
use crate::language_service::scanner::TokenType;
use crate::language_service::tree::{NodeId, NodeType, ParseError};

impl Parser<'_> {
    pub(super) fn parse_operator(&mut self) -> Parsed {
        let operator = ["/", "*", "+", "-", "="].iter().any(|d| self.peek_delim(d))
            || self.peek_one(&[
                TokenType::Dashmatch,
                TokenType::Includes,
                TokenType::SubstringOperator,
                TokenType::PrefixOperator,
                TokenType::SuffixOperator,
            ]);
        if !operator {
            return None;
        }
        let node = self.create(NodeType::Operator);
        self.consume_token();
        Some(self.finish(node))
    }

    fn parse_unary_operator(&mut self) -> Parsed {
        if !self.peek_delim("+") && !self.peek_delim("-") {
            return None;
        }
        let node = self.create(NodeType::Undefined);
        self.consume_token();
        Some(self.finish(node))
    }

    pub(super) fn parse_prio(&mut self) -> Parsed {
        if !self.peek(TokenType::Exclamation) {
            return None;
        }
        let node = self.create(NodeType::Prio);
        if self.accept(TokenType::Exclamation) && self.accept_ident("important") {
            return Some(self.finish(node));
        }
        None
    }

    pub(super) fn parse_expression(&mut self, stop_on_comma: bool) -> Parsed {
        let node = self.create(NodeType::Expression);
        let first = self.parse_binary_expression(None, None);
        if !self.add(node, first) {
            return None;
        }
        loop {
            if self.peek(TokenType::Comma) {
                if stop_on_comma {
                    return Some(self.finish(node));
                }
                self.consume_token();
            }
            let next = self.parse_binary_expression(None, None);
            if !self.add(node, next) {
                break;
            }
        }
        Some(self.finish(node))
    }

    fn parse_unicode_range(&mut self) -> Parsed {
        if !self.peek_ident("u") {
            return None;
        }
        let node = self.create(NodeType::UnicodeRange);
        if !self.accept_unicode_range() {
            return None;
        }
        Some(self.finish(node))
    }

    fn parse_named_line(&mut self) -> Parsed {
        if !self.peek(TokenType::BracketL) {
            return None;
        }
        let node = self.create(NodeType::GridLine);
        self.consume_token();
        loop {
            let identifier = self.parse_ident();
            if !self.add(node, identifier) {
                break;
            }
        }
        if !self.accept(TokenType::BracketR) {
            return Some(self.finish_error(node, ParseError::RightSquareBracketExpected));
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_binary_expression(&mut self, left: Parsed, operator: Parsed) -> Parsed {
        let node = self.create(NodeType::BinaryExpression);
        let left = left.or_else(|| self.parse_term());
        if !self.tree.set(node, left, None) {
            return None;
        }
        let operator = operator.or_else(|| self.parse_operator());
        if !self.tree.set(node, operator, None) {
            return Some(self.finish(node));
        }
        let right = self.parse_term();
        if !self.tree.set(node, right, None) {
            return Some(self.finish_error(node, ParseError::TermExpected));
        }
        let node = self.finish(node);
        let node = match self.parse_operator() {
            Some(operator) => self.parse_binary_expression(Some(node), Some(operator))?,
            None => node,
        };
        Some(self.finish(node))
    }

    pub(super) fn parse_term(&mut self) -> Parsed {
        let node = self.create(NodeType::Term);
        let operator = self.parse_unary_operator();
        self.tree.set(node, operator, None);
        let expression = self.parse_term_expression();
        if self.tree.set(node, expression, None) {
            return Some(self.finish(node));
        }
        None
    }

    pub(super) fn parse_term_expression(&mut self) -> Parsed {
        self.parse_uri_literal()
            .or_else(|| self.parse_unicode_range())
            .or_else(|| self.parse_function())
            .or_else(|| self.parse_ident())
            .or_else(|| self.parse_string_literal())
            .or_else(|| self.parse_numeric())
            .or_else(|| self.parse_hex_color())
            .or_else(|| self.parse_operation())
            .or_else(|| self.parse_named_line())
    }

    fn parse_operation(&mut self) -> Parsed {
        if !self.peek(TokenType::ParenthesisL) {
            return None;
        }
        let node = self.create(NodeType::Undefined);
        self.consume_token();
        let expression = self.parse_expression(false);
        self.add(node, expression);
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_numeric(&mut self) -> Parsed {
        let numeric = self.peek_one(&[
            TokenType::Num,
            TokenType::Percentage,
            TokenType::Resolution,
            TokenType::Length,
            TokenType::Ems,
            TokenType::Exs,
            TokenType::Angle,
            TokenType::Time,
            TokenType::Dimension,
            TokenType::ContainerQueryLength,
            TokenType::Freq,
        ]);
        if !numeric {
            return None;
        }
        let node = self.create(NodeType::NumericValue);
        self.consume_token();
        Some(self.finish(node))
    }

    pub(super) fn parse_string_literal(&mut self) -> Parsed {
        if !self.peek(TokenType::String) && !self.peek(TokenType::BadString) {
            return None;
        }
        let node = self.create(NodeType::StringLiteral);
        self.consume_token();
        Some(self.finish(node))
    }

    pub(super) fn parse_uri_literal(&mut self) -> Parsed {
        let url = self.peek(TokenType::Ident) && {
            let text = self.text().to_ascii_lowercase();
            text == "url" || text == "url-prefix"
        };
        if !url {
            return None;
        }
        let mark = self.mark();
        let node = self.create(NodeType::UriLiteral);
        self.accept(TokenType::Ident);
        if self.has_whitespace() || !self.peek(TokenType::ParenthesisL) {
            self.restore_at_mark(mark);
            return None;
        }
        self.consume_token();
        let argument = self.parse_url_argument();
        self.add(node, argument);
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }

    fn parse_url_argument(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        if !self.accept(TokenType::String)
            && !self.accept(TokenType::BadString)
            && !self.accept_unquoted_string()
        {
            return None;
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_ident(&mut self) -> Parsed {
        if !self.peek(TokenType::Ident) {
            return None;
        }
        let node = self.create(NodeType::Identifier);
        self.consume_token();
        Some(self.finish(node))
    }

    fn parse_function(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::Function);
        let branches = self.peek_ident("if");
        let identifier = self.parse_function_identifier();
        if !self.tree.set(node, identifier, Some(0)) {
            return None;
        }
        if self.has_whitespace() || !self.accept(TokenType::ParenthesisL) {
            self.restore_at_mark(mark);
            return None;
        }
        let arguments = self.tree.list(node);
        let separator = if branches {
            TokenType::SemiColon
        } else {
            TokenType::Comma
        };
        let argument = self.parse_argument(branches);
        if self.add(arguments, argument) {
            while self.accept(separator) {
                if self.peek(TokenType::ParenthesisR) {
                    break;
                }
                let argument = self.parse_argument(branches);
                if !self.add(arguments, argument) {
                    self.mark_error(node, ParseError::ExpressionExpected);
                }
            }
        }
        if !self.accept(TokenType::ParenthesisR) {
            return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
        }
        Some(self.finish(node))
    }

    fn parse_argument(&mut self, branch: bool) -> Parsed {
        if branch {
            Some(self.parse_if_branch())
        } else {
            self.parse_function_argument()
        }
    }

    fn parse_function_identifier(&mut self) -> Parsed {
        if !self.peek(TokenType::Ident) {
            return None;
        }
        let node = self.create(NodeType::Identifier);
        if self.accept_ident("progid") {
            if self.accept(TokenType::Colon) {
                while self.accept(TokenType::Ident) && self.accept_delim(".") {}
            }
            return Some(self.finish(node));
        }
        self.consume_token();
        Some(self.finish(node))
    }

    fn parse_function_argument(&mut self) -> Parsed {
        let node = self.create(NodeType::FunctionArgument);
        let value = self.parse_expression(true);
        if self.tree.set(node, value, Some(0)) {
            return Some(self.finish(node));
        }
        None
    }

    fn parse_if_branch(&mut self) -> NodeId {
        let node = self.create(NodeType::Undefined);
        let condition = self.parse_if_condition();
        if !self.add(node, condition) {
            return self.finish_resync(
                node,
                ParseError::IfConditionExpected,
                NONE,
                &[TokenType::SemiColon],
            );
        }
        if !self.accept(TokenType::Colon) {
            return self.finish_resync(
                node,
                ParseError::ColonExpected,
                NONE,
                &[TokenType::SemiColon],
            );
        }
        let expression = self.parse_expression(false);
        self.add(node, expression);
        self.finish(node)
    }

    fn parse_if_condition(&mut self) -> Parsed {
        if self.peek_ident("else") {
            let node = self.create(NodeType::Undefined);
            let identifier = self.parse_ident();
            self.add(node, identifier);
            return Some(self.finish(node));
        }
        self.parse_boolean_expression()
    }

    pub(super) fn parse_if_test(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        let stop = &[TokenType::Colon];
        for word in ["supports", "media", "style"] {
            if !self.accept_ident(word) {
                continue;
            }
            if self.has_whitespace() || !self.accept(TokenType::ParenthesisL) {
                return Some(self.finish_resync(
                    node,
                    ParseError::LeftParenthesisExpected,
                    NONE,
                    stop,
                ));
            }
            let inner = match word {
                "supports" => self
                    .try_to_parse_declaration(None)
                    .unwrap_or_else(|| self.parse_supports_condition()),
                "media" => {
                    let mark = self.mark();
                    let condition = self.parse_media_condition();
                    if self.tree.is_erroneous(condition, false) {
                        self.restore_at_mark(mark);
                        self.parse_media_feature()
                    } else {
                        condition
                    }
                }
                _ => self.parse_style_query(),
            };
            self.add(node, Some(inner));
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    NONE,
                    stop,
                ));
            }
            return Some(self.finish(node));
        }
        None
    }

    fn parse_hex_color(&mut self) -> Parsed {
        let hex = self.peek(TokenType::Hash) && {
            let text = self.text();
            let digits = &text[1..];
            matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
        };
        if !hex {
            return None;
        }
        let node = self.create(NodeType::HexColorValue);
        self.consume_token();
        Some(self.finish(node))
    }
}
