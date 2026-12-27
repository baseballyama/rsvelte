//! Reads the tokens of an abbreviation as properties with their values.

use crate::tokens::{Color, Invalid, Kind, Number, Read, Token, tokens};

/// How deep functions nest at most, so that no line overflows the stack.
const DEEPEST: usize = 100;

/// One property of an abbreviation, such as `m10` in `m10+p5`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    /// `None` for a value alone, such as `#fff`.
    pub(crate) name: Option<String>,
    /// The values between commas.
    pub(crate) values: Vec<Value>,
    pub(crate) is_important: bool,
}

pub(crate) type Value = Vec<Term>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Term {
    Literal(String),
    CustomProperty(String),
    Number(Number),
    Color(Color),
    Quoted(String),
    Field {
        number: Option<u32>,
        name: String,
        /// The word right after it, such as the unit `s` in `${1:0}s`.
        after: String,
        /// Whether no space parts it from the term before it.
        is_glued: bool,
    },
    Call {
        name: String,
        arguments: Vec<Value>,
    },
}

/// The properties of `abbreviation`.
pub(crate) fn nodes(abbreviation: &str) -> Read<Vec<Node>> {
    let tokens = tokens(abbreviation, false)?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        in_value: false,
    };
    let mut nodes = Vec::new();
    while parser.peek().is_some() {
        if let Some(node) = parser.node()? {
            nodes.push(node);
        } else if !parser.eat(&Kind::Sibling) {
            return Err(Invalid);
        }
    }
    Ok(nodes)
}

/// The values between the commas of `text`, a value of a snippet.
pub(crate) fn values(text: &str) -> Read<Vec<Value>> {
    let tokens = tokens(text, true)?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        in_value: true,
    };
    let node = parser.node()?.ok_or(Invalid)?;
    if parser.peek().is_some() {
        return Err(Invalid);
    }
    Ok(node.values)
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    /// Whether it reads the value of a snippet, where blanks part the terms.
    in_value: bool,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Kind> {
        self.tokens.get(self.at).map(|token| &token.kind)
    }

    fn eat(&mut self, wanted: &Kind) -> bool {
        let found = self.peek() == Some(wanted);
        self.at += usize::from(found);
        found
    }

    fn node(&mut self) -> Read<Option<Node>> {
        let mut node = Node {
            name: None,
            values: Vec::new(),
            is_important: false,
        };
        let after = self.tokens.get(self.at + 1).map(|token| &token.kind);
        if self.in_value {
            self.eat(&Kind::Blank);
        } else if let Some(Kind::Literal(name)) = self.peek()
            && !matches!(after, Some(Kind::Open | Kind::Close))
        {
            node.name = Some(name.clone());
            self.at += 1;
            self.eat(&Kind::Delimiter);
        }
        loop {
            if self.eat(&Kind::Important) {
                node.is_important = true;
                continue;
            }
            let value = self.value(self.in_value, 0)?;
            if !value.is_empty() {
                node.values.push(value);
            } else if !self.eat(&Kind::Comma) {
                break;
            }
        }
        let is_empty = node.name.is_none() && node.values.is_empty() && !node.is_important;
        Ok((!is_empty).then_some(node))
    }

    /// The terms up to a comma or what no value holds.
    fn value(&mut self, has_blanks: bool, depth: usize) -> Read<Value> {
        let mut value = Vec::new();
        while let Some(token) = self.tokens.get(self.at) {
            let term = match &token.kind {
                Kind::Delimiter => {
                    self.at += 1;
                    continue;
                }
                Kind::Blank if has_blanks => {
                    self.at += 1;
                    continue;
                }
                Kind::Literal(name) => {
                    self.at += 1;
                    let term = if self.eat(&Kind::Open) {
                        Term::Call {
                            name: name.clone(),
                            arguments: self.arguments(depth + 1)?,
                        }
                    } else if self.at > 1
                        && self.tokens[self.at - 2].end == token.start
                        && let Some(Term::Field { after, .. }) = value.last_mut()
                    {
                        after.clone_from(name);
                        continue;
                    } else {
                        Term::Literal(name.clone())
                    };
                    value.push(term);
                    continue;
                }
                Kind::CustomProperty(name) => Term::CustomProperty(name.clone()),
                Kind::Number(number) => Term::Number(number.clone()),
                Kind::Color(color) => Term::Color(*color),
                Kind::Quoted(text) => Term::Quoted(text.clone()),
                Kind::Field { number, name } => Term::Field {
                    number: *number,
                    name: name.clone(),
                    after: String::new(),
                    is_glued: !matches!(value.last(), None | Some(Term::Call { .. }))
                        && self.tokens[self.at - 1].end == token.start
                        && self.tokens[self.at - 1].kind != Kind::Blank,
                },
                Kind::Open
                | Kind::Close
                | Kind::Blank
                | Kind::Sibling
                | Kind::Important
                | Kind::Comma => break,
            };
            self.at += 1;
            value.push(term);
        }
        Ok(value)
    }

    fn arguments(&mut self, depth: usize) -> Read<Vec<Value>> {
        if depth > DEEPEST {
            return Err(Invalid);
        }
        let mut arguments = Vec::new();
        while self.peek().is_some() && !self.eat(&Kind::Close) {
            let argument = self.value(true, depth)?;
            if !argument.is_empty() {
                arguments.push(argument);
            } else if !self.eat(&Kind::Comma) && self.peek() != Some(&Kind::Close) {
                return Err(Invalid);
            }
        }
        Ok(arguments)
    }
}
