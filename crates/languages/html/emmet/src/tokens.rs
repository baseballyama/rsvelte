//! The tokens of an abbreviation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bracket {
    /// `(` and `)`
    Group,
    /// `[` and `]`
    Attributes,
    /// `{` and `}`
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operator {
    Child,
    Sibling,
    Climb,
    Class,
    Identifier,
    Close,
    Equal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    Literal(String),
    Space(&'a str),
    Quote(char),
    Open(Bracket),
    Close(Bracket),
    Operator(Operator),
    Repeat(Repeat),
    /// `$$@^-3`: the number of the repetition.
    Number(Number),
    /// `$#`: the text an editor wraps, which a completion never has.
    Wrapped,
    /// `${1:name}`
    Field {
        index: u32,
        name: &'a str,
    },
    /// `${name}`
    Variable(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repeat {
    /// `*3`
    Times(usize),
    /// `*` alone: once for each line of the text an editor wraps.
    Implied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Number {
    /// How many digits it has at least.
    pub(crate) digits: usize,
    pub(crate) reverse: bool,
    pub(crate) base: usize,
    /// How many repetitions further out it counts.
    pub(crate) parent: usize,
}

struct Lexer<'a> {
    text: &'a str,
    at: usize,
    in_attributes: i32,
    in_text: i32,
    quote: Option<char>,
}

/// The tokens of `text`; `None` where a character fits nowhere.
pub(crate) fn tokens(text: &str) -> Option<Vec<Token<'_>>> {
    let mut lexer = Lexer {
        text,
        at: 0,
        in_attributes: 0,
        in_text: 0,
        quote: None,
    };
    let mut tokens = Vec::new();
    while lexer.at < text.len() {
        let token = lexer.token()?;
        match token {
            Token::Quote(quote) if lexer.quote == Some(quote) => lexer.quote = None,
            Token::Quote(quote) => lexer.quote = Some(quote),
            Token::Open(Bracket::Attributes) => lexer.in_attributes += 1,
            Token::Close(Bracket::Attributes) => lexer.in_attributes -= 1,
            Token::Open(Bracket::Text) => lexer.in_text += 1,
            Token::Close(Bracket::Text) => lexer.in_text -= 1,
            _ => {}
        }
        tokens.push(token);
    }
    Some(tokens)
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn eat(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            self.at += wanted.len_utf8();
        }
        found
    }

    fn eat_while(&mut self, wanted: impl Fn(char) -> bool) -> &'a str {
        let rest = &self.text[self.at..];
        let end = rest.find(|c| !wanted(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn token(&mut self) -> Option<Token<'a>> {
        let first = self.peek()?;
        if first == '$' {
            return self.dollar();
        }
        if self.eat('*') {
            return Some(Token::Repeat(
                number(self.eat_while(is_digit)).map_or(Repeat::Implied, Repeat::Times),
            ));
        }
        if is_space(first) {
            return Some(Token::Space(self.eat_while(is_space)));
        }
        let start = self.at;
        let literal = self.literal();
        if self.at > start {
            return Some(Token::Literal(literal));
        }
        self.at += first.len_utf8();
        if let Some(operator) = operator(first) {
            return Some(Token::Operator(operator));
        }
        Some(match first {
            '"' | '\'' => Token::Quote(first),
            '(' => Token::Open(Bracket::Group),
            ')' => Token::Close(Bracket::Group),
            '[' => Token::Open(Bracket::Attributes),
            ']' => Token::Close(Bracket::Attributes),
            '{' => Token::Open(Bracket::Text),
            '}' => Token::Close(Bracket::Text),
            _ => return None,
        })
    }

    /// A field, a variable, `$#` or a repetition's number.
    fn dollar(&mut self) -> Option<Token<'a>> {
        let rest = &self.text[self.at..];
        if (self.in_text != 0 || self.in_attributes != 0) && rest.starts_with("${") {
            self.at += 2;
            let digits = self.eat_while(is_digit);
            let token = if let Some(index) = number(digits) {
                let name = if self.eat(':') {
                    self.placeholder()?
                } else {
                    ""
                };
                let index = u32::try_from(index).ok()?;
                Token::Field { index, name }
            } else if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                Token::Variable(self.placeholder()?)
            } else {
                Token::Variable("")
            };
            return self.eat('}').then_some(token);
        }
        if rest.starts_with("$#") {
            self.at += 2;
            return Some(Token::Wrapped);
        }
        let digits = self.eat_while(|c| c == '$').len();
        let mut counted = Number {
            digits,
            reverse: false,
            base: 1,
            parent: 0,
        };
        if self.eat('@') {
            counted.parent = self.eat_while(|c| c == '^').len();
            counted.reverse = self.eat('-');
            if let Some(base) = number(self.eat_while(is_digit)) {
                counted.base = base;
            }
        }
        Some(Token::Number(counted))
    }

    /// The name of a field, up to the `}` that closes it.
    fn placeholder(&mut self) -> Option<&'a str> {
        let start = self.at;
        let mut open = 0_usize;
        while let Some(c) = self.peek() {
            match c {
                '{' => open += 1,
                '}' if open == 0 => break,
                '}' => open -= 1,
                _ => {}
            }
            self.at += c.len_utf8();
        }
        (open == 0).then(|| &self.text[start..self.at])
    }

    /// Text up to a character that means something where it is.
    fn literal(&mut self) -> String {
        let outer = self.in_text;
        let mut value = String::new();
        while let Some(c) = self.peek() {
            if c == '\\' {
                self.at += 1;
                if let Some(escaped) = self.peek() {
                    value.push(escaped);
                    self.at += escaped.len_utf8();
                }
                continue;
            }
            if !self.divides_digits(c) {
                if self.quote == Some(c) || c == '$' || self.is_operator(c) {
                    break;
                }
                if outer != 0 {
                    // Braces inside a text are part of it, such as `{{name}}`.
                    match c {
                        '{' => self.in_text += 1,
                        '}' if self.in_text > outer => self.in_text -= 1,
                        '}' => break,
                        _ => {}
                    }
                } else if self.quote.is_none() {
                    let ends = if self.in_attributes == 0 {
                        !is_name(c)
                    } else {
                        is_space(c) || is_bracket(c) || matches!(c, '"' | '\'')
                    };
                    if ends {
                        break;
                    }
                }
            }
            value.push(c);
            self.at += c.len_utf8();
        }
        value
    }

    /// Whether `c` is the `/` of a class name such as `w-1/2`.
    fn divides_digits(&self, c: char) -> bool {
        let bytes = self.text.as_bytes();
        c == '/'
            && self.quote.is_none()
            && self.in_text == 0
            && self.in_attributes == 0
            && self.at > 0
            && bytes[self.at - 1].is_ascii_digit()
            && bytes.get(self.at + 1).is_some_and(u8::is_ascii_digit)
    }

    fn is_operator(&self, c: char) -> bool {
        self.quote.is_none()
            && self.in_text == 0
            && operator(c).is_some_and(|found| self.in_attributes == 0 || found == Operator::Equal)
    }
}

const fn operator(c: char) -> Option<Operator> {
    Some(match c {
        '>' => Operator::Child,
        '+' => Operator::Sibling,
        '^' => Operator::Climb,
        '.' => Operator::Class,
        '#' => Operator::Identifier,
        '/' => Operator::Close,
        '=' => Operator::Equal,
        _ => return None,
    })
}

/// `digits` as a number, the largest one where it is larger; `None` where there are none.
fn number(digits: &str) -> Option<usize> {
    (!digits.is_empty()).then(|| digits.parse().unwrap_or(usize::MAX))
}

const fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{a0}' | '\n' | '\r')
}

const fn is_bracket(c: char) -> bool {
    matches!(c, '(' | ')' | '[' | ']' | '{' | '}')
}

const fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '-' | ':' | '!' | 'ä' | 'Ä' | 'ö' | 'Ö' | 'ü' | 'Ü')
}
