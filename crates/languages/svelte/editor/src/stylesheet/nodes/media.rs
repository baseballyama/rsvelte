//! The queries of `@media` and `@container` as the language service's parser reads them: queries
//! apart by commas, each a media type, a container name or conditions in parentheses, each holding
//! a feature's name and value.

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::language_service::{Kind as Token, Token as Scanned};

use super::{Kind, NodeId, Nodes, expression, supports};

/// Adds the queries that `tokens` write to the query list `list`.
pub(super) fn queries(nodes: &mut Nodes, list: NodeId, tokens: &[Scanned], text: &str) {
    let mut parser = Parser {
        nodes,
        tokens,
        text,
        at: 0,
    };
    while let Some(query) = parser.query() {
        parser.nodes.attach(list, query);
        if !parser.accept(Token::Comma) {
            break;
        }
    }
}

/// Adds the names and queries of containers that `tokens` write to the at-rule `parent`.
pub(super) fn containers(nodes: &mut Nodes, parent: NodeId, tokens: &[Scanned], text: &str) {
    let mut parser = Parser {
        nodes,
        tokens,
        text,
        at: 0,
    };
    let mut first = true;
    loop {
        if let Some(name) = parser.identifier() {
            parser.nodes.attach(parent, name);
        }
        let Some(query) = parser.container_query(first) else {
            break;
        };
        parser.nodes.attach(parent, query);
        first = false;
        if !parser.accept(Token::Comma) {
            break;
        }
    }
}

struct Parser<'a> {
    nodes: &'a mut Nodes,
    tokens: &'a [Scanned],
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Scanned> {
        self.tokens.get(self.at).copied()
    }

    fn accept(&mut self, kind: Token) -> bool {
        let found = self.peek().is_some_and(|token| token.kind == kind);
        self.at += usize::from(found);
        found
    }

    /// The identifier `word` in lowercase, as the parser's `acceptIdent` takes it.
    fn accept_word(&mut self, word: &str) -> bool {
        let found = self.peek().is_some_and(|token| {
            token.kind == Token::Ident && token.span.text(self.text).to_lowercase() == word
        });
        self.at += usize::from(found);
        found
    }

    fn accept_delimiter(&mut self, delimiter: char) -> bool {
        self.accept(Token::Delim(delimiter))
    }

    /// A node of `kind` from the token at `start` to the last token taken, with `children`.
    fn finish(&mut self, kind: Kind, start: usize, children: &[NodeId]) -> NodeId {
        let offset = self.tokens.get(start).map_or_else(
            || self.tokens.last().map_or(0, |token| token.span.end_offset),
            |token| token.span.start_offset,
        );
        let end = if self.at > start {
            self.tokens[self.at - 1].span.end_offset
        } else {
            offset
        };
        let node = self.nodes.alloc(kind, Some(Span::new(offset, end)));
        for &child in children {
            self.nodes.attach(node, child);
        }
        node
    }

    /// The parser skips the rest of the query after an error, up to the block.
    const fn skip_rest(&mut self) {
        self.at = self.tokens.len();
    }

    fn identifier(&mut self) -> Option<NodeId> {
        if !self.peek().is_some_and(|token| token.kind == Token::Ident) {
            return None;
        }
        self.at += 1;
        Some(self.finish(Kind::Identifier, self.at - 1, &[]))
    }

    fn query(&mut self) -> Option<NodeId> {
        let start = self.at;
        self.accept_word("not");
        if self.peek().is_some_and(|token| token.kind == Token::ParenL) {
            self.at = start;
            let condition = self.condition();
            return Some(self.finish(Kind::MediaQuery, start, &[condition]));
        }
        self.accept_word("only");
        let mut children = vec![self.identifier()?];
        if self.accept_word("and") {
            children.push(self.condition());
        }
        Some(self.finish(Kind::MediaQuery, start, &children))
    }

    fn condition(&mut self) -> NodeId {
        let start = self.at;
        let mut children = Vec::new();
        self.accept_word("not");
        loop {
            if !self.accept(Token::ParenL) {
                self.skip_rest();
                break;
            }
            let nested = self.peek().is_some_and(|token| {
                token.kind == Token::ParenL
                    || (token.kind == Token::Ident
                        && token.span.text(self.text).to_lowercase() == "not")
            });
            children.push(if nested {
                self.condition()
            } else {
                self.feature()
            });
            if !self.accept(Token::ParenR) {
                self.skip_rest();
                break;
            }
            if !(self.accept_word("and") || self.accept_word("or")) {
                break;
            }
        }
        self.finish(Kind::MediaCondition, start, &children)
    }

    fn feature(&mut self) -> NodeId {
        let start = self.at;
        let mut children = Vec::new();
        let complete = if let Some(name) = self.identifier() {
            children.push(name);
            if self.accept(Token::Colon) {
                self.value_into(&mut children)
            } else if self.range_operator() {
                self.value_into(&mut children)
                    && (!self.range_operator() || self.value_into(&mut children))
            } else {
                true
            }
        } else if self.value_into(&mut children) {
            self.range_operator()
                && self.identifier().map(|name| children.push(name)).is_some()
                && (!self.range_operator() || self.value_into(&mut children))
        } else {
            false
        };
        if !complete {
            // The parser skips to the `)` that ends the feature.
            while self.peek().is_some_and(|token| token.kind != Token::ParenR) {
                self.at += 1;
            }
        }
        self.finish(Kind::MediaFeature, start, &children)
    }

    fn range_operator(&mut self) -> bool {
        if self.accept_delimiter('<') || self.accept_delimiter('>') {
            let touching = self.peek().is_some_and(|token| {
                token.span.start_offset == self.tokens[self.at - 1].span.end_offset
            });
            if touching {
                self.accept_delimiter('=');
            }
            return true;
        }
        self.accept_delimiter('=')
    }

    /// Adds a ratio such as `16/9` or a term to `children`, if one comes next.
    fn value_into(&mut self, children: &mut Vec<NodeId>) -> bool {
        let value = self.ratio().or_else(|| {
            expression::term_expression(self.nodes, self.tokens, self.text, &mut self.at)
        });
        value.map(|value| children.push(value)).is_some()
    }

    fn ratio(&mut self) -> Option<NodeId> {
        let start = self.at;
        let numeric = |token: Option<Scanned>| {
            token.is_some_and(|token| {
                matches!(
                    token.kind,
                    Token::Number | Token::Percentage | Token::Dimension
                )
            })
        };
        if !numeric(self.peek()) {
            return None;
        }
        self.at += 1;
        if !self.accept_delimiter('/') {
            self.at = start;
            return None;
        }
        if numeric(self.peek()) {
            self.at += 1;
        }
        Some(self.finish(Kind::RatioValue, start, &[]))
    }

    /// A query of conditions joined by `and` or `or`; the first may be missing where `optional`.
    fn container_query(&mut self, optional: bool) -> Option<NodeId> {
        let start = self.at;
        let mut children = Vec::new();
        if self.accept_word("not") {
            children.push(self.container_in_parentheses(false)?);
        } else {
            // Only an optional query can be missing, and it leaves no node.
            let first = self.container_in_parentheses(optional)?;
            children.push(first);
            let joiner = self
                .peek()
                .filter(|token| token.kind == Token::Ident)
                .map(|token| token.span.text(self.text).to_lowercase())
                .filter(|word| word == "and" || word == "or");
            if let Some(joiner) = joiner {
                while self.accept_word(&joiner) {
                    if let Some(next) = self.container_in_parentheses(false) {
                        children.push(next);
                    }
                }
            }
        }
        Some(self.finish(Kind::Node, start, &children))
    }

    /// A query or a feature in parentheses, or a style query in `style(…)`.
    fn container_in_parentheses(&mut self, optional: bool) -> Option<NodeId> {
        let start = self.at;
        let mut children = Vec::new();
        if self.accept(Token::ParenL) {
            let nested = self.peek().is_some_and(|token| {
                token.kind == Token::ParenL
                    || (token.kind == Token::Ident
                        && token.span.text(self.text).to_lowercase() == "not")
            });
            if nested {
                children.extend(self.container_query(false));
            } else {
                children.push(self.feature());
            }
            if !self.accept(Token::ParenR) {
                self.skip_rest();
            }
        } else if self.accept_word("style") {
            let touching = self.peek().is_some_and(|token| {
                token.kind == Token::ParenL
                    && token.span.start_offset == self.tokens[self.at - 1].span.end_offset
            });
            if !touching {
                self.skip_rest();
                return Some(self.finish(Kind::Node, start, &children));
            }
            self.at += 1;
            children.push(self.style_query());
            if !self.accept(Token::ParenR) {
                self.skip_rest();
            }
        } else if optional {
            return None;
        } else {
            self.skip_rest();
        }
        Some(self.finish(Kind::Node, start, &children))
    }

    /// The conditions of a style query, or one declaration.
    fn style_query(&mut self) -> NodeId {
        let start = self.at;
        let mut children = Vec::new();
        if self.accept_word("not") {
            children.push(self.style_in_parentheses());
        } else if self.peek().is_some_and(|token| token.kind == Token::ParenL) {
            children.push(self.style_in_parentheses());
            let joiner = self
                .peek()
                .filter(|token| token.kind == Token::Ident)
                .map(|token| token.span.text(self.text).to_lowercase())
                .filter(|word| word == "and" || word == "or");
            if let Some(joiner) = joiner {
                while self.accept_word(&joiner) {
                    children.push(self.style_in_parentheses());
                }
            }
        } else if let Some(declaration) =
            supports::declaration(self.nodes, self.tokens, self.text, &mut self.at)
        {
            children.push(declaration);
        }
        self.finish(Kind::Node, start, &children)
    }

    fn style_in_parentheses(&mut self) -> NodeId {
        let start = self.at;
        let mut children = Vec::new();
        if self.accept(Token::ParenL) {
            children.push(self.style_query());
            if !self.accept(Token::ParenR) {
                self.skip_rest();
            }
        } else {
            self.skip_rest();
        }
        self.finish(Kind::Node, start, &children)
    }
}
