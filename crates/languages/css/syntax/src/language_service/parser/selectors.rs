use super::{Parsed, Parser};
use crate::language_service::scanner::{Dialect, TokenType};
use crate::language_service::tree::{NodeType, ParseError};

impl Parser<'_> {
    pub(super) fn parse_selector(&mut self, nested: bool) -> Parsed {
        if self.dialect == Dialect::Less {
            return self.less_selector(nested);
        }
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
            let combinator = self.parse_combinator();
            self.add(node, combinator);
        }
        content.then(|| self.finish(node))
    }

    pub(super) fn parse_combinator(&mut self) -> Parsed {
        if self.peek_delim(">") {
            let node = self.create(NodeType::Undefined);
            self.consume_token();
            let mark = self.mark();
            if !self.has_whitespace() && self.accept_delim(">") {
                if !self.has_whitespace() && self.accept_delim(">") {
                    self.tree.get_mut(node).kind =
                        NodeType::SelectorCombinatorShadowPiercingDescendant;
                    return Some(self.finish(node));
                }
                self.restore_at_mark(mark);
            }
            self.tree.get_mut(node).kind = NodeType::SelectorCombinatorParent;
            return Some(self.finish(node));
        }
        if self.peek_delim("+") || self.peek_delim("~") {
            let kind = if self.peek_delim("+") {
                NodeType::SelectorCombinatorSibling
            } else {
                NodeType::SelectorCombinatorAllSiblings
            };
            let node = self.create(kind);
            self.consume_token();
            return Some(self.finish(node));
        }
        if self.peek_delim("/") {
            let node = self.create(NodeType::Undefined);
            self.consume_token();
            let mark = self.mark();
            if !self.has_whitespace()
                && self.accept_ident("deep")
                && !self.has_whitespace()
                && self.accept_delim("/")
            {
                self.tree.get_mut(node).kind = NodeType::SelectorCombinatorShadowPiercingDescendant;
                return Some(self.finish(node));
            }
            self.restore_at_mark(mark);
        }
        None
    }

    pub(super) fn parse_simple_selector(&mut self) -> Parsed {
        let node = self.create(NodeType::SimpleSelector);
        let mut count = 0;
        let first = self
            .parse_element_name()
            .or_else(|| self.parse_nesting_selector());
        if self.add(node, first) {
            count += 1;
        }
        while count == 0 || !self.has_whitespace() {
            let body = self.parse_simple_selector_body();
            if !self.add(node, body) {
                break;
            }
            count += 1;
        }
        (count > 0).then(|| self.finish(node))
    }

    pub(super) fn parse_nesting_selector(&mut self) -> Parsed {
        if !self.peek_delim("&") {
            return None;
        }
        let node = self.create(NodeType::SelectorCombinator);
        self.consume_token();
        // SCSS and Less read a suffix such as `&-item` or `&__item`.
        if self.dialect != Dialect::Standard {
            while !self.has_whitespace()
                && (self.accept_delim("-")
                    || self.accept(TokenType::Num)
                    || self.accept(TokenType::Dimension)
                    || {
                        let identifier = self.parse_ident();
                        self.add(node, identifier)
                    }
                    || self.accept_delim("&"))
            {}
        }
        Some(self.finish(node))
    }

    fn parse_simple_selector_body(&mut self) -> Parsed {
        if self.dialect == Dialect::Scss
            && let Some(placeholder) = self.scss_selector_placeholder()
        {
            return Some(placeholder);
        }
        self.parse_pseudo()
            .or_else(|| self.parse_hash())
            .or_else(|| self.parse_class())
            .or_else(|| self.parse_attrib())
    }

    fn parse_hash(&mut self) -> Parsed {
        if !self.peek(TokenType::Hash) && !self.peek_delim("#") {
            return None;
        }
        let node = self.create(NodeType::IdentifierSelector);
        if self.accept_delim("#") {
            if self.has_whitespace() {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
            let identifier = self.parse_selector_ident();
            if !self.add(node, identifier) {
                return Some(self.finish_error(node, ParseError::IdentifierExpected));
            }
        } else {
            self.consume_token();
        }
        Some(self.finish(node))
    }

    fn parse_class(&mut self) -> Parsed {
        if !self.peek_delim(".") {
            return None;
        }
        let node = self.create(NodeType::ClassSelector);
        self.consume_token();
        if self.has_whitespace() {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        let identifier = self.parse_selector_ident();
        if !self.add(node, identifier) {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        Some(self.finish(node))
    }

    fn parse_selector_ident(&mut self) -> Parsed {
        if self.dialect == Dialect::Less {
            return self.less_selector_ident();
        }
        self.parse_ident()
    }

    fn parse_element_name(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::ElementNameSelector);
        let prefix = self.parse_namespace_prefix();
        self.add(node, prefix);
        let identifier = self.parse_selector_ident();
        if !self.add(node, identifier) && !self.accept_delim("*") {
            self.restore_at_mark(mark);
            return None;
        }
        // SCSS reads `name(` as a function, not a selector.
        if self.dialect == Dialect::Scss
            && !self.has_whitespace()
            && self.peek(TokenType::ParenthesisL)
        {
            self.restore_at_mark(mark);
            return None;
        }
        Some(self.finish(node))
    }

    fn parse_namespace_prefix(&mut self) -> Parsed {
        let mark = self.mark();
        let node = self.create(NodeType::NamespacePrefix);
        let identifier = self.parse_ident();
        if !self.add(node, identifier) {
            self.accept_delim("*");
        }
        if !self.accept_delim("|") {
            self.restore_at_mark(mark);
            return None;
        }
        Some(self.finish(node))
    }

    fn parse_attrib(&mut self) -> Parsed {
        if !self.peek(TokenType::BracketL) {
            return None;
        }
        let node = self.create(NodeType::AttributeSelector);
        self.consume_token();
        let prefix = self.parse_namespace_prefix();
        self.tree.set(node, prefix, None);
        let identifier = self.parse_ident();
        if !self.tree.set(node, identifier, None) {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        let operator = self.parse_operator();
        if self.tree.set(node, operator, None) {
            let value = self.parse_binary_expression(None, None);
            self.tree.set(node, value, None);
            self.accept_ident("i");
            self.accept_ident("s");
        }
        if !self.accept(TokenType::BracketR) {
            return Some(self.finish_error(node, ParseError::RightSquareBracketExpected));
        }
        Some(self.finish(node))
    }

    fn parse_pseudo(&mut self) -> Parsed {
        if self.dialect == Dialect::Less
            && let Some(extend) = self.less_pseudo_extend()
        {
            return Some(extend);
        }
        let node = self.try_parse_pseudo_identifier()?;
        if !self.has_whitespace() && self.accept(TokenType::ParenthesisL) {
            let selectors = self.try_as_selector();
            let has_selector = self.add(node, selectors);
            if !has_selector {
                while !self.peek_ident("of") {
                    let term = self.parse_term();
                    if self.add(node, term) {
                        continue;
                    }
                    let operator = self.parse_operator();
                    if !self.add(node, operator) {
                        break;
                    }
                }
                if self.accept_ident("of") {
                    let selectors = self.try_as_selector();
                    if !self.add(node, selectors) {
                        return Some(self.finish_error(node, ParseError::SelectorExpected));
                    }
                }
            }
            if !self.accept(TokenType::ParenthesisR) {
                return Some(self.finish_error(node, ParseError::RightParenthesisExpected));
            }
        }
        Some(self.finish(node))
    }

    /// The selectors in a pseudo-class's parentheses, or none and the parser where it was.
    fn try_as_selector(&mut self) -> Parsed {
        let mark = self.mark();
        let selectors = self.create(NodeType::SelectorList);
        let parsed = 'parse: {
            let first = self.parse_selector(true);
            if !self.add(selectors, first) {
                break 'parse None;
            }
            while self.accept(TokenType::Comma) {
                let next = self.parse_selector(true);
                if !self.add(selectors, next) {
                    break;
                }
            }
            self.peek(TokenType::ParenthesisR)
                .then(|| self.finish(selectors))
        };
        if parsed.is_none() {
            self.restore_at_mark(mark);
        }
        parsed
    }

    fn try_parse_pseudo_identifier(&mut self) -> Parsed {
        if self.dialect == Dialect::Scss
            && let Some(interpolation) = self.scss_interpolation()
        {
            return Some(interpolation);
        }
        if !self.peek(TokenType::Colon) {
            return None;
        }
        let mark = self.mark();
        let node = self.create(NodeType::PseudoSelector);
        self.consume_token();
        if self.has_whitespace() {
            self.restore_at_mark(mark);
            return None;
        }
        self.accept(TokenType::Colon);
        if self.has_whitespace() {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        let identifier = self.parse_ident();
        if !self.add(node, identifier) {
            return Some(self.finish_error(node, ParseError::IdentifierExpected));
        }
        Some(self.finish(node))
    }
}
