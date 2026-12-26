//! Cuts an abbreviation, or the value of a snippet, into tokens.

/// The abbreviation does not read as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Invalid;

pub(crate) type Read<T> = Result<T, Invalid>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    /// A name or a keyword.
    Literal(String),
    /// `--name`
    CustomProperty(String),
    Number(Number),
    Color(Color),
    /// A string with its quotes.
    Quoted(String),
    /// A tab stop, or a variable where it has no number.
    Field {
        number: Option<u32>,
        name: String,
    },
    Open,
    Close,
    Blank,
    /// `+`, between two properties.
    Sibling,
    /// `!`
    Important,
    /// `,`
    Comma,
    /// `:` or `-`, between a property and its values.
    Delimiter,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Number {
    pub(crate) value: f64,
    /// Whether it is written with a `.`, which gives it another unit.
    pub(crate) has_point: bool,
    pub(crate) unit: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Color {
    pub(crate) red: u8,
    pub(crate) green: u8,
    pub(crate) blue: u8,
    pub(crate) alpha: f64,
}

/// The tokens of `text`: an abbreviation, or with `in_value` a snippet's value.
pub(crate) fn tokens(text: &str, in_value: bool) -> Read<Vec<Token>> {
    let mut scanner = Scanner { text, at: 0 };
    let mut tokens: Vec<Token> = Vec::new();
    let mut open = 0_usize;
    while scanner.at < text.len() {
        let token = scanner.token(open == 0 && !in_value)?;
        match token.kind {
            Kind::Open => {
                if open == 0 {
                    merge_name(text, &mut tokens);
                }
                open += 1;
            }
            Kind::Close => open = open.checked_sub(1).ok_or(Invalid)?,
            _ => {}
        }
        // After a color or a number without a unit, `-` parts it from the next value.
        let ends_value = match &token.kind {
            Kind::Color(_) => true,
            Kind::Number(number) => number.unit.is_empty(),
            _ => false,
        };
        tokens.push(token);
        if ends_value && let Some(operator) = scanner.operator() {
            tokens.push(operator);
        }
    }
    Ok(tokens)
}

/// Makes one name of the names and numbers `tokens` ends with, as `scale3d` before a `(`.
fn merge_name(text: &str, tokens: &mut Vec<Token>) {
    let is_part = |token: &Token| matches!(token.kind, Kind::Literal(_) | Kind::Number(_));
    let first = (tokens.iter().rposition(|token| !is_part(token))).map_or(0, |at| at + 1);
    if let [start, ..] = &tokens[first..]
        && let Some(end) = tokens.last()
    {
        let (start, end) = (start.start, end.end);
        tokens.truncate(first);
        tokens.push(Token {
            kind: Kind::Literal(text[start..end].to_owned()),
            start,
            end,
        });
    }
}

struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scanner<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn eat(&mut self, wanted: u8) -> bool {
        self.eat_if(|byte| byte == wanted)
    }

    fn eat_if(&mut self, wanted: impl Fn(u8) -> bool) -> bool {
        let found = self.peek().is_some_and(wanted);
        self.at += usize::from(found);
        found
    }

    /// The text of the bytes from here that are `wanted`, which are all ASCII.
    fn eat_while(&mut self, wanted: impl Fn(u8) -> bool) -> &'a str {
        let start = self.at;
        while self.eat_if(&wanted) {}
        &self.text[start..self.at]
    }

    /// The next token; `is_short` where a name ends at a digit or a `-`, as `m10-20` does.
    fn token(&mut self, is_short: bool) -> Read<Token> {
        let start = self.at;
        let kind = if self.text[start..].starts_with("${") {
            self.field()?
        } else if self.text[start..].starts_with("--") {
            self.at += 2;
            self.eat_while(is_keyword);
            Kind::CustomProperty(self.text[start..self.at].to_owned())
        } else if let Some(number) = self.number() {
            Kind::Number(number)
        } else if self.eat(b'#') {
            (self.color()).map_or_else(|| Kind::Literal("#".to_owned()), Kind::Color)
        } else if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            let rest = &self.text[start + 1..];
            // A string without its end goes on to the end of the text.
            let length = rest.find(char::from(quote)).unwrap_or(rest.len());
            self.at = (start + length + 2).min(self.text.len());
            let quote = char::from(quote);
            Kind::Quoted(format!("{quote}{}{quote}", &rest[..length]))
        } else if self.eat(b'(') {
            Kind::Open
        } else if self.eat(b')') {
            Kind::Close
        } else if let Some(operator) = self.operator() {
            return Ok(operator);
        } else if !self.eat_while(|byte| byte.is_ascii_whitespace()).is_empty() {
            Kind::Blank
        } else {
            self.literal(is_short);
            if self.at == start {
                return Err(Invalid);
            }
            Kind::Literal(self.text[start..self.at].to_owned())
        };
        Ok(Token {
            kind,
            start,
            end: self.at,
        })
    }

    fn operator(&mut self) -> Option<Token> {
        let start = self.at;
        let kind = match self.peek()? {
            b'+' => Kind::Sibling,
            b'!' => Kind::Important,
            b',' => Kind::Comma,
            b':' | b'-' => Kind::Delimiter,
            _ => return None,
        };
        self.at += 1;
        Some(Token {
            kind,
            start,
            end: self.at,
        })
    }

    /// The tab stop `${1:name}` or the variable `${name}` here.
    fn field(&mut self) -> Read<Kind> {
        self.at += 2;
        let digits = self.eat_while(|byte| byte.is_ascii_digit());
        let number = if digits.is_empty() {
            None
        } else {
            Some(digits.parse().map_err(|_too_large| Invalid)?)
        };
        let has_name = number.is_none() || self.eat(b':');
        let start = self.at;
        let mut depth = 0_usize;
        while has_name && let Some(byte) = self.peek() {
            match byte {
                b'{' => depth += 1,
                b'}' if depth == 0 => break,
                b'}' => depth -= 1,
                _ => {}
            }
            self.at += 1;
        }
        let name = self.text[start..self.at].to_owned();
        if !self.eat(b'}') || (number.is_none() && name.is_empty()) {
            return Err(Invalid);
        }
        Ok(Kind::Field { number, name })
    }

    /// The number here with its unit, which is a `%` or a name.
    fn number(&mut self) -> Option<Number> {
        let start = self.at;
        self.eat(b'-');
        let has_whole = !self.eat_while(|byte| byte.is_ascii_digit()).is_empty();
        let has_point = self.eat(b'.');
        let has_fraction = has_point && !self.eat_while(|byte| byte.is_ascii_digit()).is_empty();
        if !has_whole && !has_fraction {
            self.at = start;
            return None;
        }
        let Ok(value) = self.text[start..self.at].parse() else {
            self.at = start;
            return None;
        };
        let unit = if self.eat(b'%') {
            "%"
        } else {
            self.eat_while(is_letter)
        };
        Some(Number {
            value,
            has_point,
            unit: unit.to_owned(),
        })
    }

    /// The color after a `#`: `fff`, one digit or two for a gray, `t` for transparent, and `.5`
    /// after it for how opaque it is.
    fn color(&mut self) -> Option<Color> {
        let digits = self.eat_while(|byte| byte.is_ascii_hexdigit());
        let is_transparent = digits.is_empty() && self.eat(b't');
        let alpha = self.eat(b'.').then(|| {
            let fraction = self.eat_while(|byte| byte.is_ascii_digit());
            format!("0.{fraction}")
                .parse()
                .ok()
                .filter(|_| !fraction.is_empty())
                .unwrap_or(1.0)
        });
        if digits.is_empty() && !is_transparent && alpha.is_none() && self.at < self.text.len() {
            return None;
        }
        let digit = |at: usize| {
            let hex = digits.as_bytes().get(at % digits.len().max(1));
            hex.and_then(|&hex| char::from(hex).to_digit(16))
                .unwrap_or(0) as u8
        };
        let pair = |first: usize, second: usize| digit(first) * 16 + digit(second);
        let [red, green, blue] = match digits.len() {
            0..=2 => [pair(0, 1); 3],
            3 => [pair(0, 0), pair(1, 1), pair(2, 2)],
            _ => [pair(0, 1), pair(2, 3), pair(4, 5)],
        };
        Some(Color {
            red,
            green,
            blue,
            alpha: alpha.unwrap_or(if is_transparent { 0.0 } else { 1.0 }),
        })
    }

    fn literal(&mut self, is_short: bool) {
        let start = self.at;
        if self.eat_if(|byte| matches!(byte, b'@' | b'$')) {
            // A variable after a property's name ends at a value of its own.
            self.eat_while(if start > 0 { is_keyword } else { is_name });
        } else if self.eat_if(is_letter) {
            self.eat_while(if is_short { is_name } else { is_keyword });
        } else {
            self.eat(b'.');
            self.eat_while(is_name);
        }
    }
}

const fn is_letter(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

const fn is_name(byte: u8) -> bool {
    is_letter(byte) || matches!(byte, b'%' | b'/')
}

const fn is_keyword(byte: u8) -> bool {
    is_letter(byte) || byte.is_ascii_digit() || byte == b'-'
}
