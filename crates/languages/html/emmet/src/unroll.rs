//! An abbreviation as the nodes it stands for, one for each repetition.

use std::ops::Range;

use crate::parse::{self, Attribute as Written, Element, Statement};
use crate::settings::Settings;
use crate::tokens::{self, Bracket, Number, Operator, Repeat, Token};

/// How many repetitions an abbreviation writes at most, all of its `*` together.
const MOST_REPETITIONS: usize = 1000;

#[derive(Clone, Debug, Default)]
pub(crate) struct Node {
    /// `None` for a text alone.
    pub(crate) name: Option<String>,
    pub(crate) value: Option<Vec<Part>>,
    pub(crate) attributes: Option<Vec<Attribute>>,
    pub(crate) children: Vec<Self>,
    /// Which repetition it is, where it is repeated.
    pub(crate) repetition: Option<usize>,
    pub(crate) self_closing: bool,
}

/// A piece of text with tab stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Text(String),
    Field { index: u32, name: String },
}

#[derive(Clone, Debug)]
pub(crate) struct Attribute {
    pub(crate) name: String,
    pub(crate) value: Option<Vec<Part>>,
    /// Written `name.`: it needs no value.
    pub(crate) boolean: bool,
    /// Written `!name`: it is left out where it has no value.
    pub(crate) implied: bool,
    pub(crate) delimiter: Delimiter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delimiter {
    None,
    Quotes,
    Braces,
}

impl Node {
    /// Whether it is a text alone, with neither a name nor attributes.
    pub(crate) const fn is_text(&self) -> bool {
        self.name.is_none() && self.attributes.is_none()
    }
}

/// The nodes `abbreviation` stands for before its snippets are resolved.
pub(crate) fn unrolled(abbreviation: &str, settings: &Settings) -> Option<Vec<Node>> {
    let tokens = tokens::tokens(abbreviation)?;
    let statements = parse::statements(&tokens).ok()?;
    let mut unroll = Unroll {
        tokens: &tokens,
        settings,
        repeaters: Vec::new(),
        left: MOST_REPETITIONS,
        wrapped: false,
    };
    unroll.all(&statements)
}

struct Unroll<'a> {
    tokens: &'a [Token<'a>],
    settings: &'a Settings,
    /// The repetition being written and how many there are, from the outermost.
    repeaters: Vec<(usize, usize)>,
    left: usize,
    /// Whether the place of the text an editor wraps is known.
    wrapped: bool,
}

impl Unroll<'_> {
    fn all(&mut self, statements: &[Statement]) -> Option<Vec<Node>> {
        let mut nodes = Vec::new();
        for statement in statements {
            self.statement(statement, &mut nodes)?;
        }
        Some(nodes)
    }

    fn statement(&mut self, statement: &Statement, out: &mut Vec<Node>) -> Option<()> {
        let Some(repeat) = statement.repeat else {
            return self.once(statement, None, out);
        };
        let (count, implied) = match repeat {
            Repeat::Times(count) => (count.max(1), false),
            Repeat::Implied => (1, true),
        };
        self.repeaters.push((0, count));
        for repetition in 0..count {
            if let Some(last) = self.repeaters.last_mut() {
                last.0 = repetition;
            }
            let before = out.len();
            self.once(statement, Some(repetition), out)?;
            if implied
                && !self.wrapped
                && let Some(last) = out[before..].last_mut()
            {
                // The wrapped text goes here; there is none, but it leaves no tab stop.
                deepest(last).value.get_or_insert_default();
            }
            self.left = self.left.saturating_sub(1);
            if self.left == 0 {
                break;
            }
        }
        self.repeaters.pop();
        self.wrapped |= implied;
        Some(())
    }

    fn once(
        &mut self,
        statement: &Statement,
        repetition: Option<usize>,
        out: &mut Vec<Node>,
    ) -> Option<()> {
        if let Some(element) = &statement.element {
            return self.element(element, &statement.children, repetition, out);
        }
        let mut nodes = self.all(&statement.children)?;
        if repetition.is_some() {
            for node in &mut nodes {
                node.repetition = node.repetition.or(repetition);
            }
        }
        out.append(&mut nodes);
        Some(())
    }

    fn element(
        &mut self,
        element: &Element,
        children: &[Statement],
        repetition: Option<usize>,
        out: &mut Vec<Node>,
    ) -> Option<()> {
        let name = match &element.name {
            Some(name) => Some(self.string(name.clone())?).filter(|name| !name.is_empty()),
            None => None,
        };
        let value = match &element.value {
            Some(value) => Some(self.parts(value.clone())?),
            None => None,
        };
        let mut children = self.all(children)?;
        let attributes = match &element.attributes {
            Some(attributes) => Some(
                (attributes.iter())
                    .map(|attribute| self.attribute(attribute))
                    .collect::<Option<Vec<_>>>()?,
            ),
            None => None,
        };
        let mut node = Node {
            name,
            value,
            attributes,
            children: Vec::new(),
            repetition,
            self_closing: element.self_closing,
        };
        if node.is_text() {
            // A text without a tab stop has no place for children, which follow it.
            if !node.value.as_ref()?.iter().any(Part::is_field) {
                out.push(node);
                out.append(&mut children);
                return Some(());
            }
        }
        node.children = children;
        out.push(node);
        Some(())
    }

    fn attribute(&mut self, attribute: &Written) -> Option<Attribute> {
        let (name, value) = match attribute {
            Written::Short { name, value } => ((*name).to_owned(), value),
            Written::Named { name, value } => (self.string(name.clone())?, value),
        };
        let implied = name.starts_with('!');
        let boolean = name.ends_with('.');
        let bare = name.strip_prefix('!').unwrap_or(&name);
        let bare = bare.strip_suffix('.').unwrap_or(bare);
        let mut delimiter = Delimiter::None;
        let value = match value.clone() {
            Some(mut value) => {
                match self.tokens[value.start] {
                    Token::Quote(_) => {
                        delimiter = Delimiter::Quotes;
                        value = value.start + 1..value.end - 1;
                    }
                    Token::Open(Bracket::Text) => {
                        delimiter = Delimiter::Braces;
                        value.start += 1;
                        if !value.is_empty()
                            && self.tokens[value.end - 1] == Token::Close(Bracket::Text)
                        {
                            value.end -= 1;
                        }
                    }
                    _ => {}
                }
                Some(self.parts(value)?)
            }
            None => None,
        };
        Some(Attribute {
            name: bare.to_owned(),
            value,
            boolean,
            implied,
            delimiter,
        })
    }

    /// The tokens of `range` as text; `None` where one of them writes none.
    fn string(&mut self, range: Range<usize>) -> Option<String> {
        let tokens = self.tokens;
        let mut out = String::new();
        for token in &tokens[range] {
            self.write(token, &mut out)?;
        }
        Some(out)
    }

    /// The tokens of `range` as text with its tab stops apart.
    fn parts(&mut self, range: Range<usize>) -> Option<Vec<Part>> {
        let tokens = self.tokens;
        let mut parts = Vec::new();
        let mut text = String::new();
        for token in &tokens[range] {
            if let Token::Field { index, name } = *token {
                if !text.is_empty() {
                    parts.push(Part::Text(std::mem::take(&mut text)));
                }
                let name = name.to_owned();
                parts.push(Part::Field { index, name });
            } else {
                self.write(token, &mut text)?;
            }
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        Some(parts)
    }

    fn write(&mut self, token: &Token<'_>, out: &mut String) -> Option<()> {
        match token {
            Token::Literal(text) => out.push_str(text),
            Token::Space(text) => out.push_str(text),
            Token::Quote(quote) => out.push(*quote),
            Token::Open(bracket) => out.push(match bracket {
                Bracket::Group => '(',
                Bracket::Attributes => '[',
                Bracket::Text => '{',
            }),
            Token::Close(bracket) => out.push(match bracket {
                Bracket::Group => ')',
                Bracket::Attributes => ']',
                Bracket::Text => '}',
            }),
            Token::Operator(operator) => out.push(match operator {
                Operator::Child => '>',
                Operator::Sibling => '+',
                Operator::Climb => '^',
                Operator::Class => '.',
                Operator::Identifier => '#',
                Operator::Close => '/',
                Operator::Equal => '=',
            }),
            Token::Repeat(_) => return None,
            Token::Number(number) => out.push_str(&self.number(*number)),
            Token::Wrapped => self.wrapped = true,
            Token::Field { index, name } => out.push_str(&field(*index, name)),
            Token::Variable(name) => out.push_str(self.settings.variable(name)),
        }
        Some(())
    }

    fn number(&self, number: Number) -> String {
        let mut value = 1;
        if let Some((&(repetition, count), outer)) = self.repeaters.split_last() {
            value = if number.reverse {
                number.base.saturating_add(count - repetition - 1)
            } else {
                number.base.saturating_add(repetition)
            };
            // Counting past the outermost repetition counts by the outermost.
            let further = outer.len().saturating_sub(number.parent);
            if number.parent > 0
                && let Some(&(repetition, _)) = outer.get(further)
            {
                value = value.saturating_add(count.saturating_mul(repetition));
            }
        }
        format!("{value:0>digits$}", digits = number.digits)
    }
}

/// A tab stop as an editor reads it.
pub(crate) fn field(index: u32, name: &str) -> String {
    if name.is_empty() {
        format!("${{{index}}}")
    } else {
        format!("${{{index}:{name}}}")
    }
}

impl Part {
    pub(crate) const fn is_field(&self) -> bool {
        matches!(self, Self::Field { .. })
    }
}

/// The last node of the last node of `node`, and so on down.
pub(crate) fn deepest(node: &mut Node) -> &mut Node {
    if node.children.is_empty() {
        return node;
    }
    let last = node.children.len() - 1;
    deepest(&mut node.children[last])
}
