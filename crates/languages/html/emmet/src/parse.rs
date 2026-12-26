//! An abbreviation's tokens as a tree of the elements and groups they write.

use std::ops::Range;

use crate::tokens::{Bracket, Operator, Repeat, Token};

/// The tokens write no abbreviation.
#[derive(Debug)]
pub(crate) struct Invalid;

type Read<T> = Result<T, Invalid>;

/// How deep an abbreviation nests at most, so that no line overflows the stack.
const DEEPEST: usize = 100;

#[derive(Debug)]
pub(crate) struct Statement {
    /// `None` for a group.
    pub(crate) element: Option<Element>,
    pub(crate) repeat: Option<Repeat>,
    pub(crate) children: Vec<Self>,
}

/// An element as written, each part as a range of the tokens.
#[derive(Debug, Default)]
pub(crate) struct Element {
    pub(crate) name: Option<Range<usize>>,
    pub(crate) attributes: Option<Vec<Attribute>>,
    pub(crate) value: Option<Range<usize>>,
    pub(crate) self_closing: bool,
}

#[derive(Debug)]
pub(crate) enum Attribute {
    /// `#name` or `.name`
    Short {
        name: &'static str,
        value: Option<Range<usize>>,
    },
    /// `[name=value]`
    Named {
        name: Range<usize>,
        value: Option<Range<usize>>,
    },
}

impl Element {
    const fn is_empty(&self) -> bool {
        self.name.is_none() && self.value.is_none() && self.attributes.is_none()
    }
}

pub(crate) fn statements(tokens: &[Token<'_>]) -> Read<Vec<Statement>> {
    let mut parser = Parser { tokens, at: 0 };
    let statements = parser.statements(0)?;
    if parser.at < tokens.len() {
        return Err(Invalid);
    }
    Ok(statements)
}

struct Parser<'a> {
    tokens: &'a [Token<'a>],
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token<'_>> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, wanted: &Token<'_>) -> bool {
        let found = self.peek() == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn eat_operator(&mut self, wanted: Operator) -> bool {
        self.eat(&Token::Operator(wanted))
    }

    fn repeat(&mut self) -> Option<Repeat> {
        let Some(&Token::Repeat(repeat)) = self.peek() else {
            return None;
        };
        self.at += 1;
        Some(repeat)
    }

    /// The statements up to a token that starts none, `depth` levels down.
    fn statements(&mut self, depth: usize) -> Read<Vec<Statement>> {
        let mut statements = Vec::new();
        // The statements whose children are being read, from the outermost.
        let mut open: Vec<Statement> = Vec::new();
        while let Some(statement) = self.statement(depth + open.len())? {
            if self.eat_operator(Operator::Child) {
                open.push(statement);
                continue;
            }
            attach(&mut open, &mut statements, statement);
            if self.eat_operator(Operator::Sibling) {
                continue;
            }
            while self.eat_operator(Operator::Climb) {
                if let Some(parent) = open.pop() {
                    attach(&mut open, &mut statements, parent);
                }
            }
        }
        while let Some(parent) = open.pop() {
            attach(&mut open, &mut statements, parent);
        }
        Ok(statements)
    }

    fn statement(&mut self, depth: usize) -> Read<Option<Statement>> {
        if depth > DEEPEST {
            return Err(Invalid);
        }
        if let Some(statement) = self.element()? {
            return Ok(Some(statement));
        }
        if !self.eat(&Token::Open(Bracket::Group)) {
            return Ok(None);
        }
        let children = self.statements(depth + 1)?;
        // A group still open at the end is read as closed.
        let closed = self.eat(&Token::Close(Bracket::Group));
        if !closed && self.peek().is_some() {
            return Err(Invalid);
        }
        Ok(Some(Statement {
            element: None,
            repeat: self.repeat(),
            children,
        }))
    }

    fn element(&mut self) -> Read<Option<Statement>> {
        let mut element = Element::default();
        let mut repeat = None;
        let start = self.at;
        while let Some(Token::Literal(_) | Token::Number(_) | Token::Wrapped) = self.peek() {
            self.at += 1;
        }
        if self.at > start {
            element.name = Some(start..self.at);
        }
        loop {
            if repeat.is_none() && !element.is_empty() {
                repeat = self.repeat();
                if repeat.is_some() {
                    continue;
                }
            }
            if element.value.is_none() {
                element.value = self.text();
                if element.value.is_some() {
                    continue;
                }
            }
            let Some(mut found) = self.attributes()? else {
                break;
            };
            (element.attributes.get_or_insert_default()).append(&mut found);
        }
        if element.is_empty() {
            return Ok(None);
        }
        if self.eat_operator(Operator::Close) {
            element.self_closing = true;
            repeat = repeat.or_else(|| self.repeat());
        }
        Ok(Some(Statement {
            element: Some(element),
            repeat,
            children: Vec::new(),
        }))
    }

    /// The tokens between the braces of a text, which may be open at the end.
    fn text(&mut self) -> Option<Range<usize>> {
        if !self.eat(&Token::Open(Bracket::Text)) {
            return None;
        }
        let start = self.at;
        let mut open = 0_usize;
        while let Some(token) = self.tokens.get(self.at) {
            self.at += 1;
            match token {
                Token::Open(Bracket::Text) => open += 1,
                Token::Close(Bracket::Text) if open == 0 => return Some(start..self.at - 1),
                Token::Close(Bracket::Text) => open -= 1,
                _ => {}
            }
        }
        Some(start..self.at)
    }

    /// `#id`, `.class` or `[…]`; `None` where none starts here.
    fn attributes(&mut self) -> Read<Option<Vec<Attribute>>> {
        for (operator, name) in [(Operator::Identifier, "id"), (Operator::Class, "class")] {
            if self.eat_operator(operator) {
                while self.eat_operator(operator) {}
                let value = self.literal(false);
                return Ok(Some(vec![Attribute::Short { name, value }]));
            }
        }
        if !self.eat(&Token::Open(Bracket::Attributes)) {
            return Ok(None);
        }
        let mut attributes = Vec::new();
        while let Some(token) = self.peek() {
            if *token == Token::Close(Bracket::Attributes) {
                self.at += 1;
                break;
            }
            if matches!(token, Token::Space(_)) {
                self.at += 1;
                continue;
            }
            // A value without a name has no attribute to go to.
            if self.quoted()?.is_some() {
                continue;
            }
            let name = self.literal(true).ok_or(Invalid)?;
            let value = if self.eat_operator(Operator::Equal) {
                self.quoted()?.or_else(|| self.literal(true))
            } else {
                None
            };
            attributes.push(Attribute::Named { name, value });
        }
        Ok(Some(attributes))
    }

    /// A quoted value with its quotes, which must both be there.
    fn quoted(&mut self) -> Read<Option<Range<usize>>> {
        let start = self.at;
        let Some(quote @ Token::Quote(_)) = self.tokens.get(start) else {
            return Ok(None);
        };
        let length = (self.tokens[start + 1..].iter())
            .position(|token| token == quote)
            .ok_or(Invalid)?;
        self.at = start + length + 2;
        Ok(Some(start..self.at))
    }

    /// Unquoted text, with whole brackets in it where `brackets`.
    fn literal(&mut self, brackets: bool) -> Option<Range<usize>> {
        let start = self.at;
        let mut open = [0_usize; 3];
        while let Some(token) = self.peek() {
            if open[Bracket::Text as usize] > 0 {
                match token {
                    Token::Open(Bracket::Text) => open[Bracket::Text as usize] += 1,
                    Token::Close(Bracket::Text) => open[Bracket::Text as usize] -= 1,
                    _ => {}
                }
            } else {
                match *token {
                    Token::Quote(_) | Token::Operator(_) | Token::Space(_) | Token::Repeat(_) => {
                        break;
                    }
                    Token::Open(_) | Token::Close(_) if !brackets => break,
                    Token::Open(bracket) => open[bracket as usize] += 1,
                    Token::Close(bracket) if open[bracket as usize] == 0 => break,
                    Token::Close(bracket) => open[bracket as usize] -= 1,
                    _ => {}
                }
            }
            self.at += 1;
        }
        (self.at > start).then_some(start..self.at)
    }
}

/// Puts `statement` in the innermost of `open`, or in `statements` where none is open.
fn attach(open: &mut [Statement], statements: &mut Vec<Statement>, statement: Statement) {
    match open.last_mut() {
        Some(parent) => parent.children.push(statement),
        None => statements.push(statement),
    }
}
