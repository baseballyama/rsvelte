//! A declaration's value as the language service's parser reads it: an expression of terms joined
//! by operators and commas, or for a custom property whose value is no such expression, the raw
//! tokens.

use rsvelte_stylesheet_syntax::language_service::{Kind as Token, Token as Scanned};

use super::{Kind, NodeId, Nodes};

/// Adds the value and the `!important` of the declaration `parent` from its `tokens`, and gives
/// where the declaration ends; `None` when it has no value. The value of a custom property is an
/// expression only where one reads it whole and a `;`, or the `)` that `stopped` it, follows.
pub(super) fn value(
    nodes: &mut Nodes,
    parent: NodeId,
    tokens: &[Scanned],
    text: &str,
    custom: bool,
    stopped: bool,
) -> Option<u32> {
    let mut parser = Parser {
        nodes,
        tokens,
        text,
        at: 0,
        error: false,
    };
    let expression = parser.expression(false);
    let prio = parser.prio();
    let whole = parser.at == tokens.len();
    if !custom || (expression.is_some() && !parser.error && whole && stopped) {
        if let Some(expression) = expression {
            parser.nodes.attach(parent, expression);
        }
        if let Some(prio) = prio.filter(|_| !custom) {
            parser.nodes.attach(parent, prio);
        }
        return (parser.at > 0).then(|| parser.last_end());
    }
    // The raw tokens up to a `!` outside brackets.
    let mut depth = 0_i32;
    let end = (tokens.iter())
        .position(|token| {
            match token.kind {
                Token::ParenL | Token::BracketL | Token::CurlyL => depth += 1,
                Token::ParenR | Token::BracketR | Token::CurlyR => depth -= 1,
                Token::Exclamation if depth == 0 => return true,
                _ => {}
            }
            false
        })
        .unwrap_or(tokens.len());
    let mut last = (end > 0).then(|| {
        let span = tokens[0].span.to(tokens[end - 1].span);
        parser.nodes.add(parent, Kind::Node, Some(span));
        span.end_offset
    });
    parser.at = end;
    if let Some(prio) = parser.prio() {
        parser.nodes.attach(parent, prio);
        last = Some(parser.last_end());
    }
    last
}

/// Runs `read` on a parser at token `at`, and moves `at` past what it reads.
fn reading<'a, T>(
    nodes: &'a mut Nodes,
    tokens: &'a [Scanned],
    text: &'a str,
    at: &mut usize,
    read: impl FnOnce(&mut Parser<'a>) -> T,
) -> T {
    let mut parser = Parser {
        nodes,
        tokens,
        text,
        at: *at,
        error: false,
    };
    let read = read(&mut parser);
    *at = parser.at;
    read
}

/// The term at token `at`, as a media feature's value.
pub(super) fn term_expression(
    nodes: &mut Nodes,
    tokens: &[Scanned],
    text: &str,
    at: &mut usize,
) -> Option<NodeId> {
    reading(nodes, tokens, text, at, Parser::term_expression)
}

/// The operator at token `at`, as an attribute selector's.
pub(super) fn operator(
    nodes: &mut Nodes,
    tokens: &[Scanned],
    text: &str,
    at: &mut usize,
) -> Option<NodeId> {
    reading(nodes, tokens, text, at, Parser::operator)
}

/// Terms joined by operators at token `at`, as an attribute selector's value.
pub(super) fn binary(
    nodes: &mut Nodes,
    tokens: &[Scanned],
    text: &str,
    at: &mut usize,
) -> Option<NodeId> {
    reading(nodes, tokens, text, at, Parser::binary)
}

/// The terms and operators of an `An+B` up to an `of`, which the parser reads one by one.
pub(super) fn nth(nodes: &mut Nodes, tokens: &[Scanned], text: &str) -> Vec<NodeId> {
    let mut at = 0;
    reading(nodes, tokens, text, &mut at, |parser| {
        let mut read = Vec::new();
        while !(parser.peek())
            .is_some_and(|token| token.kind == Token::Ident && token.span.text(text) == "of")
            && let Some(node) = parser.term().or_else(|| parser.operator())
        {
            read.push(node);
        }
        read
    })
}

struct Parser<'a> {
    nodes: &'a mut Nodes,
    tokens: &'a [Scanned],
    text: &'a str,
    at: usize,
    error: bool,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Scanned> {
        self.tokens.get(self.at).copied()
    }

    fn peek_kind(&self, kind: Token) -> bool {
        self.peek().is_some_and(|token| token.kind == kind)
    }

    fn accept(&mut self, kind: Token) -> bool {
        let found = self.peek_kind(kind);
        self.at += usize::from(found);
        found
    }

    const fn last_end(&self) -> u32 {
        self.tokens[self.at - 1].span.end_offset
    }

    /// A detached node from the token at `start` to the last one read.
    fn finish(&mut self, kind: Kind, start: usize) -> NodeId {
        let span = self.tokens[start].span.to(self.tokens[self.at - 1].span);
        self.nodes.alloc(kind, Some(span))
    }

    /// A node of the tokens from `start`, with `children`.
    fn node(&mut self, kind: Kind, start: usize, children: &[NodeId]) -> NodeId {
        let node = self.finish(kind, start);
        for &child in children {
            self.nodes.attach(node, child);
        }
        node
    }

    /// Terms joined by operators, apart by commas; with `stop_on_comma` only up to a comma.
    fn expression(&mut self, stop_on_comma: bool) -> Option<NodeId> {
        let start = self.at;
        let mut children = vec![self.binary()?];
        loop {
            if self.peek_kind(Token::Comma) {
                if stop_on_comma {
                    break;
                }
                self.at += 1;
            }
            match self.binary() {
                Some(binary) => children.push(binary),
                None => break,
            }
        }
        Some(self.node(Kind::Expression, start, &children))
    }

    fn binary(&mut self) -> Option<NodeId> {
        let start = self.at;
        let left = self.term()?;
        let Some(operator) = self.operator() else {
            return Some(self.node(Kind::BinaryExpression, start, &[left]));
        };
        let Some(right) = self.term() else {
            self.error = true;
            return Some(self.node(Kind::BinaryExpression, start, &[left, operator]));
        };
        let mut node = self.node(Kind::BinaryExpression, start, &[left, operator, right]);
        while let Some(operator) = self.operator() {
            let Some(right) = self.term() else {
                self.error = true;
                return Some(self.node(Kind::BinaryExpression, start, &[node, operator]));
            };
            node = self.node(Kind::BinaryExpression, start, &[node, operator, right]);
        }
        Some(node)
    }

    fn operator(&mut self) -> Option<NodeId> {
        let token = self.peek()?;
        let operator = matches!(
            token.kind,
            Token::Delim('/' | '*' | '+' | '-' | '=') | Token::Matcher
        );
        operator.then(|| {
            self.at += 1;
            self.finish(Kind::Operator, self.at - 1)
        })
    }

    fn term(&mut self) -> Option<NodeId> {
        let start = self.at;
        let unary = matches!(self.peek()?.kind, Token::Delim('+' | '-')).then(|| {
            self.at += 1;
            self.finish(Kind::Node, start)
        });
        let Some(expression) = self.term_expression() else {
            self.at = start;
            return None;
        };
        let children: Vec<_> = unary.into_iter().chain([expression]).collect();
        Some(self.node(Kind::Term, start, &children))
    }

    fn adjacent(&self, offset: usize) -> bool {
        let (Some(left), Some(right)) = (
            self.tokens.get(self.at + offset),
            self.tokens.get(self.at + offset + 1),
        ) else {
            return false;
        };
        left.span.end_offset == right.span.start_offset
    }

    fn term_expression(&mut self) -> Option<NodeId> {
        let token = self.peek()?;
        let start = self.at;
        let text = token.span.text(self.text);
        let call = token.kind == Token::Ident
            && self.adjacent(0)
            && self
                .tokens
                .get(self.at + 1)
                .is_some_and(|t| t.kind == Token::ParenL);
        match token.kind {
            Token::Ident
                if call
                    && (text.eq_ignore_ascii_case("url")
                        || text.eq_ignore_ascii_case("url-prefix")) =>
            {
                self.at += 2;
                let argument = matches!(
                    self.peek().map(|t| t.kind),
                    Some(Token::String | Token::BadString | Token::UnquotedString)
                )
                .then(|| {
                    self.at += 1;
                    self.finish(Kind::Node, self.at - 1)
                });
                if !self.accept(Token::ParenR) {
                    self.error = true;
                }
                Some(self.node(Kind::Uri, start, argument.as_slice()))
            }
            Token::Ident if text.eq_ignore_ascii_case("u") && self.unicode_range() => {
                Some(self.finish(Kind::Node, start))
            }
            Token::Ident if call => Some(self.function(text.eq_ignore_ascii_case("if"))),
            Token::Ident => {
                self.at += 1;
                Some(self.finish(Kind::Identifier, start))
            }
            Token::String | Token::BadString => {
                self.at += 1;
                Some(self.finish(Kind::StringLiteral, start))
            }
            Token::Number | Token::Percentage | Token::Dimension => {
                self.at += 1;
                Some(self.finish(Kind::Numeric, start))
            }
            Token::Hash if is_hex_color(text) => {
                self.at += 1;
                Some(self.finish(Kind::HexColor, start))
            }
            Token::ParenL => {
                self.at += 1;
                let inner = self.expression(false);
                if !self.accept(Token::ParenR) {
                    self.error = true;
                }
                Some(self.node(Kind::Node, start, inner.as_slice()))
            }
            Token::BracketL => {
                self.at += 1;
                let mut names = Vec::new();
                while self.peek_kind(Token::Ident) {
                    self.at += 1;
                    names.push(self.finish(Kind::Identifier, self.at - 1));
                }
                if !self.accept(Token::BracketR) {
                    self.error = true;
                }
                Some(self.node(Kind::Node, start, &names))
            }
            _ => None,
        }
    }

    /// `u+` and the code points after it, written without a gap.
    fn unicode_range(&mut self) -> bool {
        let plus =
            (self.tokens.get(self.at + 1)).is_some_and(|t| t.span.text(self.text).starts_with('+'));
        if !(self.adjacent(0) && plus) {
            return false;
        }
        self.at += 2;
        while let Some(token) = self.peek() {
            let previous = self.tokens[self.at - 1].span.end_offset;
            let continues = token.span.start_offset == previous
                && matches!(
                    token.kind,
                    Token::Number | Token::Dimension | Token::Ident | Token::Delim('?' | '-')
                );
            if !continues {
                break;
            }
            self.at += 1;
        }
        true
    }

    fn function(&mut self, conditional: bool) -> NodeId {
        let start = self.at;
        self.at += 1;
        let identifier = self.finish(Kind::Identifier, start);
        self.at += 1;
        let separator = if conditional {
            Token::Semicolon
        } else {
            Token::Comma
        };
        let mut arguments = Vec::new();
        if let Some(argument) = self.argument() {
            arguments.push(argument);
            while self.accept(separator) {
                if self.peek_kind(Token::ParenR) {
                    break;
                }
                match self.argument() {
                    Some(argument) => arguments.push(argument),
                    None => self.error = true,
                }
            }
        }
        if !self.accept(Token::ParenR) {
            self.error = true;
        }
        let function = self.finish(Kind::Function, start);
        self.nodes.attach(function, identifier);
        let list = match (arguments.first(), arguments.last()) {
            (Some(&first), Some(&last)) => {
                let span = |id| self.nodes.get(id).span.unwrap_or_default();
                Some(span(first).to(span(last)))
            }
            _ => None,
        };
        let list = self.nodes.add(function, Kind::List, list);
        for argument in arguments {
            self.nodes.attach(list, argument);
        }
        function
    }

    fn argument(&mut self) -> Option<NodeId> {
        let start = self.at;
        let expression = self.expression(true)?;
        Some(self.node(Kind::FunctionArgument, start, &[expression]))
    }

    /// `!important`, written in any case.
    fn prio(&mut self) -> Option<NodeId> {
        let start = self.at;
        if !self.accept(Token::Exclamation) {
            return None;
        }
        let important = self.peek().is_some_and(|token| {
            token.kind == Token::Ident
                && token.span.text(self.text).eq_ignore_ascii_case("important")
        });
        if !important {
            self.at = start;
            return None;
        }
        self.at += 1;
        Some(self.finish(Kind::Prio, start))
    }
}

fn is_hex_color(hash: &str) -> bool {
    let digits = &hash[1..];
    matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
}
