//! The condition of `@supports` as the language service's parser reads it: conditions in
//! parentheses joined by `and` or `or`, or one after `not`, each holding a declaration. A condition
//! nested in parentheses the parser reads but leaves out of the tree.

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::language_service::{Kind as Token, Token as Scanned};

use super::{Kind, NodeId, Nodes, expression};

/// Adds the condition that `tokens` write to the at-rule `parent`.
pub(super) fn condition(nodes: &mut Nodes, parent: NodeId, tokens: &[Scanned], text: &str) {
    let mut parser = Parser {
        nodes,
        tokens,
        text,
        at: 0,
    };
    let condition = parser.condition();
    parser.nodes.attach(parent, condition);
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

    /// A node of `kind` from the token at `start` to the last token taken.
    fn finish(&mut self, kind: Kind, start: usize) -> NodeId {
        let offset = self.tokens.get(start).map_or_else(
            || self.tokens.last().map_or(0, |token| token.span.end_offset),
            |token| token.span.start_offset,
        );
        let end = if self.at > start {
            self.tokens[self.at - 1].span.end_offset
        } else {
            offset
        };
        self.nodes.alloc(kind, Some(Span::new(offset, end)))
    }

    fn condition(&mut self) -> NodeId {
        let start = self.at;
        let mut children = Vec::new();
        if self.accept_word("not") {
            children.push(self.in_parentheses());
        } else {
            children.push(self.in_parentheses());
            let joiner = self
                .peek()
                .filter(|token| token.kind == Token::Ident)
                .map(|token| token.span.text(self.text).to_lowercase())
                .filter(|word| word == "and" || word == "or");
            if let Some(joiner) = joiner {
                while self.accept_word(&joiner) {
                    children.push(self.in_parentheses());
                }
            }
        }
        let node = self.finish(Kind::SupportsCondition, start);
        for child in children {
            self.nodes.attach(node, child);
        }
        node
    }

    fn in_parentheses(&mut self) -> NodeId {
        let start = self.at;
        if self.accept(Token::ParenL) {
            let declaration = self.declaration();
            // The parser reads a nested condition without keeping it, then the `)`.
            self.skip_past_close();
            let node = self.finish(Kind::SupportsCondition, start);
            if let Some(declaration) = declaration {
                self.nodes.attach(node, declaration);
            }
            return node;
        }
        if self.accept(Token::Ident) {
            let touching = self.peek().is_some_and(|token| {
                token.kind == Token::ParenL
                    && token.span.start_offset == self.tokens[self.at - 1].span.end_offset
            });
            if touching {
                self.at += 1;
                self.skip_past_close();
                return self.finish(Kind::SupportsCondition, start);
            }
            self.at = start;
        }
        // The parser stops before the next `(`.
        let node = self.finish(Kind::SupportsCondition, start);
        while self.peek().is_some_and(|token| token.kind != Token::ParenL) {
            self.at += 1;
        }
        node
    }

    /// Takes the tokens up to and with the `)` that closes the parentheses the parser is in.
    fn skip_past_close(&mut self) {
        let mut depth = 0_u32;
        while let Some(token) = self.peek() {
            self.at += 1;
            match token.kind {
                Token::ParenL => depth += 1,
                Token::ParenR if depth == 0 => return,
                Token::ParenR => depth -= 1,
                _ => {}
            }
        }
    }

    /// A declaration up to the `)` that closes it, if a property and a `:` start one.
    fn declaration(&mut self) -> Option<NodeId> {
        let property = self.peek().filter(|token| token.kind == Token::Ident)?;
        let colon = self.tokens.get(self.at + 1)?;
        if colon.kind != Token::Colon {
            return None;
        }
        let colon = colon.span.start_offset;
        self.at += 2;
        let mut depth = 0_u32;
        let close = self.tokens[self.at..]
            .iter()
            .position(|token| {
                match token.kind {
                    Token::ParenL => depth += 1,
                    Token::ParenR if depth == 0 => return true,
                    Token::ParenR => depth -= 1,
                    _ => {}
                }
                false
            })
            .map_or(self.tokens.len(), |at| self.at + at);
        let custom = property.span.text(self.text).starts_with("--");
        let kind = Kind::Declaration {
            colon,
            semicolon: None,
            custom,
        };
        let node = self.nodes.alloc(kind, None);
        let property_node = self.nodes.add(node, Kind::Property, Some(property.span));
        self.nodes
            .add(property_node, Kind::Identifier, Some(property.span));
        let value = &self.tokens[self.at..close];
        let end = expression::value(self.nodes, node, value, self.text, custom, None)
            .unwrap_or(colon + 1);
        self.nodes.nodes[node.0 as usize].span = Some(Span::new(property.span.start_offset, end));
        self.at = close;
        Some(node)
    }
}
