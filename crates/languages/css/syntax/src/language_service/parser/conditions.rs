//! The conditions of `@supports`, `@media`, `@container` and `if()`.

use super::{NONE, Parsed, Parser};
use crate::language_service::scanner::{Dialect, TokenType};
use crate::language_service::tree::{NodeId, NodeType, ParseError};

impl Parser<'_> {
    pub(super) fn parse_supports_condition(&mut self) -> NodeId {
        if self.dialect == Dialect::Scss
            && let Some(interpolation) = self.scss_interpolation()
        {
            return interpolation;
        }
        let node = self.create(NodeType::SupportsCondition);
        if self.accept_ident("not") {
            let condition = self.parse_supports_condition_in_parens();
            self.add(node, Some(condition));
        } else {
            let condition = self.parse_supports_condition_in_parens();
            self.add(node, Some(condition));
            if self.peek(TokenType::Ident) {
                let text = self.text().to_lowercase();
                if text == "and" || text == "or" {
                    while self.accept_ident(&text) {
                        let condition = self.parse_supports_condition_in_parens();
                        self.add(node, Some(condition));
                    }
                }
            }
        }
        self.finish(node)
    }

    fn parse_supports_condition_in_parens(&mut self) -> NodeId {
        let node = self.create(NodeType::SupportsCondition);
        if self.accept(TokenType::ParenthesisL) {
            let declaration = self.try_to_parse_declaration(Some(&[TokenType::ParenthesisR]));
            if !self.add(node, declaration) {
                // Upstream reads the condition without keeping it.
                self.parse_supports_condition();
            }
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    &[TokenType::ParenthesisR],
                    NONE,
                );
            }
            return self.finish(node);
        }
        if self.peek(TokenType::Ident) {
            let mark = self.mark();
            self.consume_token();
            if !self.has_whitespace() && self.accept(TokenType::ParenthesisL) {
                let mut open = 1;
                while self.token.kind != TokenType::Eof && open != 0 {
                    match self.token.kind {
                        TokenType::ParenthesisL => open += 1,
                        TokenType::ParenthesisR => open -= 1,
                        _ => {}
                    }
                    self.consume_token();
                }
                return self.finish(node);
            }
            self.restore_at_mark(mark);
        }
        self.finish_resync(
            node,
            ParseError::LeftParenthesisExpected,
            NONE,
            &[TokenType::ParenthesisL],
        )
    }

    pub(super) fn parse_media_query_list(&mut self) -> NodeId {
        let node = self.create(NodeType::Undefined);
        let query = self.parse_media_query();
        if !self.add(node, query) {
            return self.finish_error(node, ParseError::MediaQueryExpected);
        }
        while self.accept(TokenType::Comma) {
            let query = self.parse_media_query();
            if !self.add(node, query) {
                return self.finish_error(node, ParseError::MediaQueryExpected);
            }
        }
        self.finish(node)
    }

    fn parse_media_query(&mut self) -> Parsed {
        let query = self.parse_standard_media_query();
        if query.is_none() && self.dialect == Dialect::Less {
            let node = self.create(NodeType::MediaQuery);
            let variable = self.less_variable(false, false);
            if self.add(node, variable) {
                return Some(self.finish(node));
            }
        }
        query
    }

    fn parse_standard_media_query(&mut self) -> Parsed {
        let node = self.create(NodeType::MediaQuery);
        let mark = self.mark();
        self.accept_ident("not");
        if self.peek(TokenType::ParenthesisL) {
            self.restore_at_mark(mark);
            let condition = self.parse_media_condition();
            self.add(node, Some(condition));
        } else {
            self.accept_ident("only");
            let identifier = self.parse_ident();
            if !self.add(node, identifier) {
                return None;
            }
            if self.accept_ident("and") {
                let condition = self.parse_media_condition();
                self.add(node, Some(condition));
            }
        }
        Some(self.finish(node))
    }

    fn parse_ratio(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::RatioValue);
        self.parse_numeric()?;
        if !self.accept_delim("/") {
            self.restore_at_mark(mark);
            return None;
        }
        if self.parse_numeric().is_none() {
            return Some(self.finish_error(node, ParseError::NumberExpected));
        }
        Some(self.finish(node))
    }

    /// `_parseBooleanExpression` with `_parseIfTest`, the one test upstream passes it.
    pub(super) fn parse_boolean_expression(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        if self.accept_ident("not") {
            let group = self.parse_boolean_expression_group();
            if !self.add(node, group) {
                return None;
            }
        } else {
            let group = self.parse_boolean_expression_group();
            if !self.add(node, group) {
                return None;
            }
            for word in ["and", "or"] {
                if self.peek_ident(word) {
                    while self.accept_ident(word) {
                        let group = self.parse_boolean_expression_group();
                        if !self.add(node, group) {
                            return None;
                        }
                    }
                    break;
                }
            }
        }
        Some(self.finish(node))
    }

    fn parse_boolean_expression_group(&mut self) -> Parsed {
        let node = self.create(NodeType::Undefined);
        let mark = self.mark();
        if self.accept(TokenType::ParenthesisL) {
            let expression = self.parse_boolean_expression();
            if self.add(node, expression) {
                if !self.accept(TokenType::ParenthesisR) {
                    return Some(self.finish_resync(
                        node,
                        ParseError::RightParenthesisExpected,
                        NONE,
                        &[TokenType::CurlyL],
                    ));
                }
                return Some(self.finish(node));
            }
            self.restore_at_mark(mark);
        }
        let test = self.parse_if_test();
        if !self.add(node, test) {
            return None;
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_media_condition(&mut self) -> NodeId {
        if self.dialect == Dialect::Scss
            && let Some(interpolation) = self.scss_interpolation()
        {
            return interpolation;
        }
        let node = self.create(NodeType::MediaCondition);
        self.accept_ident("not");
        loop {
            if !self.accept(TokenType::ParenthesisL) {
                return self.finish_resync(
                    node,
                    ParseError::LeftParenthesisExpected,
                    NONE,
                    &[TokenType::CurlyL],
                );
            }
            let inner = if self.peek(TokenType::ParenthesisL) || self.peek_ident("not") {
                self.parse_media_condition()
            } else {
                self.parse_media_feature()
            };
            self.add(node, Some(inner));
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    NONE,
                    &[TokenType::CurlyL],
                );
            }
            if !(self.accept_ident("and") || self.accept_ident("or")) {
                break;
            }
        }
        self.finish(node)
    }

    pub(super) fn parse_media_feature(&mut self) -> NodeId {
        let stop = &[TokenType::ParenthesisR];
        let node = self.create(NodeType::MediaFeature);
        let name = self.parse_media_feature_name();
        if self.add(node, name) {
            if self.accept(TokenType::Colon) {
                let value = self.parse_media_feature_value();
                if !self.add(node, value) {
                    return self.finish_resync(node, ParseError::TermExpected, NONE, stop);
                }
            } else if self.parse_media_feature_range_operator() {
                let value = self.parse_media_feature_value();
                if !self.add(node, value) {
                    return self.finish_resync(node, ParseError::TermExpected, NONE, stop);
                }
                if self.parse_media_feature_range_operator() {
                    let value = self.parse_media_feature_value();
                    if !self.add(node, value) {
                        return self.finish_resync(node, ParseError::TermExpected, NONE, stop);
                    }
                }
            }
        } else {
            let value = self.parse_media_feature_value();
            if !self.add(node, value) {
                return self.finish_resync(node, ParseError::IdentifierExpected, NONE, stop);
            }
            if !self.parse_media_feature_range_operator() {
                return self.finish_resync(node, ParseError::OperatorExpected, NONE, stop);
            }
            let name = self.parse_media_feature_name();
            if !self.add(node, name) {
                return self.finish_resync(node, ParseError::IdentifierExpected, NONE, stop);
            }
            if self.parse_media_feature_range_operator() {
                let value = self.parse_media_feature_value();
                if !self.add(node, value) {
                    return self.finish_resync(node, ParseError::TermExpected, NONE, stop);
                }
            }
        }
        self.finish(node)
    }

    fn parse_media_feature_range_operator(&mut self) -> bool {
        if self.dialect == Dialect::Scss
            && (self.accept(TokenType::SmallerEqualsOperator)
                || self.accept(TokenType::GreaterEqualsOperator))
        {
            return true;
        }
        if self.accept_delim("<") || self.accept_delim(">") {
            if !self.has_whitespace() {
                self.accept_delim("=");
            }
            return true;
        }
        self.accept_delim("=")
    }

    fn parse_media_feature_name(&mut self) -> Parsed {
        match self.dialect {
            Dialect::Standard => self.parse_ident(),
            Dialect::Scss => self
                .scss_module_member()
                .or_else(|| self.parse_function())
                .or_else(|| self.parse_ident())
                .or_else(|| self.scss_variable()),
            Dialect::Less => self
                .parse_ident()
                .or_else(|| self.less_variable(false, false)),
        }
    }

    fn parse_media_feature_value(&mut self) -> Parsed {
        self.parse_ratio().or_else(|| self.parse_term_expression())
    }

    pub(super) fn parse_container_query(&mut self) -> NodeId {
        let node = self.create(NodeType::Undefined);
        if self.accept_ident("not") {
            let inner = self.parse_container_query_in_parens(false);
            self.add(node, inner);
        } else {
            let inner = self.parse_container_query_in_parens(true);
            self.add(node, inner);
            for word in ["and", "or"] {
                if self.peek_ident(word) {
                    while self.accept_ident(word) {
                        let inner = self.parse_container_query_in_parens(false);
                        self.add(node, inner);
                    }
                    break;
                }
            }
        }
        self.finish(node)
    }

    fn parse_container_query_in_parens(&mut self, optional: bool) -> Parsed {
        let node = self.create(NodeType::Undefined);
        let stop = &[TokenType::CurlyL];
        if self.accept(TokenType::ParenthesisL) {
            let inner = if self.peek_ident("not") || self.peek(TokenType::ParenthesisL) {
                self.parse_container_query()
            } else {
                self.parse_media_feature()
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
        } else if self.accept_ident("style") {
            if self.has_whitespace() || !self.accept(TokenType::ParenthesisL) {
                return Some(self.finish_resync(
                    node,
                    ParseError::LeftParenthesisExpected,
                    NONE,
                    stop,
                ));
            }
            let query = self.parse_style_query();
            self.add(node, Some(query));
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_resync(
                    node,
                    ParseError::RightParenthesisExpected,
                    NONE,
                    stop,
                ));
            }
        } else {
            if optional {
                return None;
            }
            return Some(self.finish_resync(node, ParseError::LeftParenthesisExpected, NONE, stop));
        }
        Some(self.finish(node))
    }

    pub(super) fn parse_style_query(&mut self) -> NodeId {
        let node = self.create(NodeType::Undefined);
        if self.accept_ident("not") {
            let inner = self.parse_style_in_parens();
            self.add(node, Some(inner));
        } else if self.peek(TokenType::ParenthesisL) {
            let inner = self.parse_style_in_parens();
            self.add(node, Some(inner));
            for word in ["and", "or"] {
                if self.peek_ident(word) {
                    while self.accept_ident(word) {
                        let inner = self.parse_style_in_parens();
                        self.add(node, Some(inner));
                    }
                    break;
                }
            }
        } else {
            let declaration = self.parse_declaration(Some(&[TokenType::ParenthesisR]), true);
            self.add(node, declaration);
        }
        self.finish(node)
    }

    fn parse_style_in_parens(&mut self) -> NodeId {
        let node = self.create(NodeType::Undefined);
        let stop = &[TokenType::CurlyL];
        if self.accept(TokenType::ParenthesisL) {
            let query = self.parse_style_query();
            self.add(node, Some(query));
            if !self.accept(TokenType::ParenthesisR) {
                return self.finish_resync(node, ParseError::RightParenthesisExpected, NONE, stop);
            }
        } else {
            return self.finish_resync(node, ParseError::LeftParenthesisExpected, NONE, stop);
        }
        self.finish(node)
    }
}
