//! `vscode-css-languageservice`'s `Scanner`, with its `SCSSScanner` and `LESSScanner`: the tokens
//! its parsers read, without whitespace and comments.

use std::borrow::Cow;

use rsvelte_kernel::source::positions::Span;

mod dialects;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenType {
    Ident,
    AtKeyword,
    String,
    BadString,
    UnquotedString,
    Hash,
    Num,
    Percentage,
    Dimension,
    UnicodeRange,
    Cdo,
    Cdc,
    Colon,
    SemiColon,
    CurlyL,
    CurlyR,
    ParenthesisL,
    ParenthesisR,
    BracketL,
    BracketR,
    Includes,
    Dashmatch,
    SubstringOperator,
    PrefixOperator,
    SuffixOperator,
    Delim,
    Ems,
    Exs,
    Length,
    Angle,
    Time,
    Freq,
    Exclamation,
    Resolution,
    Comma,
    Charset,
    Eof,
    ContainerQueryLength,
    EscapedJavaScript,
    BadEscapedJavaScript,
    VariableName,
    InterpolationFunction,
    EqualsOperator,
    NotEqualsOperator,
    GreaterEqualsOperator,
    SmallerEqualsOperator,
    Ellipsis,
}

/// The language a sheet is in, which picks the scanner and the parser.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dialect {
    #[default]
    Standard,
    Scss,
    Less,
}

/// A token. `id` tells two scans of the same text apart, as upstream's token objects are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    pub kind: TokenType,
    pub offset: u32,
    pub len: u32,
    pub(crate) id: u32,
}

impl Token {
    #[must_use]
    pub const fn span(&self) -> Span {
        Span::new(self.offset, self.offset + self.len)
    }

    #[must_use]
    pub const fn end(&self) -> u32 {
        self.offset + self.len
    }
}

/// The unit of a dimension the scanner gives a token type of its own.
fn unit(unit: &str) -> Option<TokenType> {
    Some(match unit {
        "em" => TokenType::Ems,
        "ex" => TokenType::Exs,
        "px" | "cm" | "mm" | "in" | "pt" | "pc" => TokenType::Length,
        "deg" | "rad" | "grad" => TokenType::Angle,
        "ms" | "s" => TokenType::Time,
        "hz" | "khz" => TokenType::Freq,
        "%" | "fr" => TokenType::Percentage,
        "dpi" | "dpcm" => TokenType::Resolution,
        "cqw" | "cqh" | "cqi" | "cqb" | "cqmin" | "cqmax" => TokenType::ContainerQueryLength,
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub struct Scanner<'a> {
    source: &'a str,
    b: &'a [u8],
    position: usize,
    end: usize,
    next_id: u32,
    dialect: Dialect,
    /// Inside `url(`, where `//` starts no comment.
    pub(crate) in_url: bool,
}

impl<'a> Scanner<'a> {
    /// Scans `span` of `source`; its end is the end of the input.
    #[must_use]
    pub const fn new(source: &'a str, span: Span) -> Self {
        Self {
            source,
            b: source.as_bytes(),
            position: span.start_offset as usize,
            end: span.end_offset as usize,
            next_id: 0,
            dialect: Dialect::Standard,
            in_url: false,
        }
    }

    /// The scanner of `dialect`.
    #[must_use]
    pub const fn with_dialect(mut self, dialect: Dialect) -> Self {
        self.dialect = dialect;
        self
    }

    #[must_use]
    pub const fn source(&self) -> &'a str {
        self.source
    }

    #[must_use]
    pub const fn position(&self) -> u32 {
        self.position as u32
    }

    pub const fn go_back_to(&mut self, position: u32) {
        self.position = position as usize;
    }

    /// The text of `token` as upstream holds it: escapes read, for the tokens it reads them in.
    #[must_use]
    pub fn text(&self, token: &Token) -> Cow<'a, str> {
        let raw = token.span().text(self.source);
        let decoded = matches!(
            token.kind,
            TokenType::Ident
                | TokenType::AtKeyword
                | TokenType::Hash
                | TokenType::String
                | TokenType::BadString
                | TokenType::UnquotedString
                | TokenType::Charset
                | TokenType::VariableName
        ) || token.kind == TokenType::Dimension
            || unit_token(token.kind);
        if decoded && raw.contains('\\') {
            Cow::Owned(unescaped(raw))
        } else {
            Cow::Borrowed(raw)
        }
    }

    const fn peek(&self, ahead: usize) -> u8 {
        let at = self.position + ahead;
        if at < self.end { self.b[at] } else { 0 }
    }

    const fn token(&mut self, kind: TokenType, start: usize) -> Token {
        self.next_id += 1;
        Token {
            kind,
            offset: start as u32,
            len: (self.position - start) as u32,
            id: self.next_id,
        }
    }

    fn advance_if(&mut self, bytes: &[u8]) -> bool {
        let at = self.position;
        if at + bytes.len() <= self.end && &self.b[at..at + bytes.len()] == bytes {
            self.position += bytes.len();
            return true;
        }
        false
    }

    fn advance_while(&mut self, condition: impl Fn(u8) -> bool) -> usize {
        let start = self.position;
        while self.position < self.end && condition(self.b[self.position]) {
            self.position += 1;
        }
        self.position - start
    }

    /// One character, which is one or more bytes.
    fn advance_char(&mut self) {
        let width = self.source[self.position..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        self.position += width;
    }

    pub fn scan(&mut self) -> Token {
        self.trivia();
        let offset = self.position;
        if self.position >= self.end {
            return self.token(TokenType::Eof, offset);
        }
        self.scan_next(offset)
    }

    pub fn scan_unquoted_string(&mut self) -> Option<Token> {
        let offset = self.position;
        self.unquoted_string()
            .then(|| self.token(TokenType::UnquotedString, offset))
    }

    /// A unicode range after a `u` the parser has read.
    pub fn try_scan_unicode(&mut self) -> Option<Token> {
        let offset = self.position;
        if self.position < self.end && self.unicode_range() {
            return Some(self.token(TokenType::UnicodeRange, offset));
        }
        self.position = offset;
        None
    }

    fn scan_next(&mut self, offset: usize) -> Token {
        let dialect = match self.dialect {
            Dialect::Standard => None,
            Dialect::Scss => self.scan_next_scss(offset),
            Dialect::Less => self.scan_next_less(offset),
        };
        if let Some(token) = dialect {
            return token;
        }
        if self.advance_if(b"<!--") {
            return self.token(TokenType::Cdo, offset);
        }
        if self.advance_if(b"-->") {
            return self.token(TokenType::Cdc, offset);
        }
        if self.ident() {
            return self.token(TokenType::Ident, offset);
        }
        if self.advance_if(b"@") {
            if self.name() {
                let kind = if &self.source[offset..self.position] == "@charset" {
                    TokenType::Charset
                } else {
                    TokenType::AtKeyword
                };
                return self.token(kind, offset);
            }
            return self.token(TokenType::Delim, offset);
        }
        if self.advance_if(b"#") {
            let kind = if self.name() {
                TokenType::Hash
            } else {
                TokenType::Delim
            };
            return self.token(kind, offset);
        }
        if self.advance_if(b"!") {
            return self.token(TokenType::Exclamation, offset);
        }
        if self.number() {
            let number_end = self.position;
            if self.advance_if(b"%") {
                return self.token(TokenType::Percentage, offset);
            }
            if self.ident() {
                let written = self.source[number_end..self.position].to_lowercase();
                let kind = unit(&written).unwrap_or(TokenType::Dimension);
                return self.token(kind, offset);
            }
            return self.token(TokenType::Num, offset);
        }
        if let Some(kind) = self.string() {
            return self.token(kind, offset);
        }
        let single = match self.peek(0) {
            b';' => Some(TokenType::SemiColon),
            b':' => Some(TokenType::Colon),
            b'{' => Some(TokenType::CurlyL),
            b'}' => Some(TokenType::CurlyR),
            b']' => Some(TokenType::BracketR),
            b'[' => Some(TokenType::BracketL),
            b'(' => Some(TokenType::ParenthesisL),
            b')' => Some(TokenType::ParenthesisR),
            b',' => Some(TokenType::Comma),
            _ => None,
        };
        if let Some(kind) = single {
            self.position += 1;
            return self.token(kind, offset);
        }
        let operator = match (self.peek(0), self.peek(1)) {
            (b'~', b'=') => Some(TokenType::Includes),
            (b'|', b'=') => Some(TokenType::Dashmatch),
            (b'*', b'=') => Some(TokenType::SubstringOperator),
            (b'^', b'=') => Some(TokenType::PrefixOperator),
            (b'$', b'=') => Some(TokenType::SuffixOperator),
            _ => None,
        };
        if let Some(kind) = operator {
            self.position += 2;
            return self.token(kind, offset);
        }
        self.advance_char();
        self.token(TokenType::Delim, offset)
    }

    fn trivia(&mut self) {
        loop {
            if self.whitespace() {
                continue;
            }
            if !self.comment() {
                return;
            }
        }
    }

    fn comment(&mut self) -> bool {
        if !self.advance_if(b"/*") {
            if self.dialect != Dialect::Standard && !self.in_url && self.advance_if(b"//") {
                self.advance_while(|c| !matches!(c, b'\n' | b'\r' | b'\x0c'));
                return true;
            }
            return false;
        }
        let rest = &self.source[self.position..self.end];
        self.position = rest
            .find("*/")
            .map_or(self.end, |at| self.position + at + 2);
        true
    }

    fn whitespace(&mut self) -> bool {
        self.advance_while(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')) > 0
    }

    fn number(&mut self) -> bool {
        let mut ahead = 0;
        if matches!(self.peek(0), b'+' | b'-') {
            ahead += 1;
        }
        let dot = self.peek(ahead) == b'.';
        if dot {
            ahead += 1;
        }
        if !self.peek(ahead).is_ascii_digit() {
            return false;
        }
        self.position += ahead + 1;
        self.advance_while(|c| c.is_ascii_digit() || (!dot && c == b'.'));
        true
    }

    fn newline(&mut self) -> bool {
        match self.peek(0) {
            b'\r' => {
                self.position += 1;
                self.advance_if(b"\n");
                true
            }
            b'\x0c' | b'\n' => {
                self.position += 1;
                true
            }
            _ => false,
        }
    }

    fn escape(&mut self, newlines: bool) -> bool {
        if self.peek(0) != b'\\' {
            return false;
        }
        // Upstream keeps the `\` read when it fails after it.
        self.position += 1;
        let hex = self.advance_while_at_most(6, |c| c.is_ascii_hexdigit());
        if hex > 0 {
            if matches!(self.peek(0), b' ' | b'\t') {
                self.position += 1;
            } else {
                self.newline();
            }
            return true;
        }
        match self.peek(0) {
            b'\r' | b'\x0c' | b'\n' => {
                if newlines {
                    return self.newline();
                }
            }
            0 if self.position >= self.end => {}
            _ => {
                self.advance_char();
                return true;
            }
        }
        false
    }

    fn advance_while_at_most(&mut self, most: usize, condition: impl Fn(u8) -> bool) -> usize {
        let mut count = 0;
        while count < most && self.position < self.end && condition(self.b[self.position]) {
            self.position += 1;
            count += 1;
        }
        count
    }

    fn string(&mut self) -> Option<TokenType> {
        let quote = self.peek(0);
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        self.position += 1;
        loop {
            let c = self.peek(0);
            let plain = c != 0 && c != quote && !matches!(c, b'\\' | b'\r' | b'\x0c' | b'\n');
            if plain {
                self.advance_char();
            } else if !self.escape(true) {
                break;
            }
        }
        if self.peek(0) == quote && self.position < self.end {
            self.position += 1;
            Some(TokenType::String)
        } else {
            Some(TokenType::BadString)
        }
    }

    fn unquoted_string(&mut self) -> bool {
        let mut content = false;
        loop {
            let c = self.peek(0);
            let plain = c != 0
                && !matches!(
                    c,
                    b'\\' | b'\'' | b'"' | b'(' | b')' | b' ' | b'\t' | b'\n' | b'\x0c' | b'\r'
                );
            if plain {
                self.advance_char();
            } else if !self.escape(false) {
                return content;
            }
            content = true;
        }
    }

    fn name(&mut self) -> bool {
        let mut matched = false;
        while self.ident_char() || self.escape(false) {
            matched = true;
        }
        matched
    }

    fn ident(&mut self) -> bool {
        let start = self.position;
        let first = if self.advance_if(b"-") {
            self.advance_if(b"-") || self.ident_first_char() || self.escape(false)
        } else {
            self.ident_first_char() || self.escape(false)
        };
        if first {
            while self.ident_char() || self.escape(false) {}
            return true;
        }
        self.position = start;
        false
    }

    fn ident_first_char(&mut self) -> bool {
        let c = self.peek(0);
        if c == b'_' || c.is_ascii_alphabetic() || (c >= 0x80 && self.position < self.end) {
            self.advance_char();
            return true;
        }
        false
    }

    fn ident_char(&mut self) -> bool {
        let c = self.peek(0);
        if c == b'-' || c.is_ascii_digit() {
            self.position += 1;
            return true;
        }
        self.ident_first_char()
    }

    fn unicode_range(&mut self) -> bool {
        if !self.advance_if(b"+") {
            return false;
        }
        let code_points =
            self.advance_while(|c| c.is_ascii_hexdigit()) + self.advance_while(|c| c == b'?');
        if !(1..=6).contains(&code_points) {
            return false;
        }
        if self.advance_if(b"-") {
            let digits = self.advance_while(|c| c.is_ascii_hexdigit());
            return (1..=6).contains(&digits);
        }
        true
    }
}

const fn unit_token(kind: TokenType) -> bool {
    matches!(
        kind,
        TokenType::Ems
            | TokenType::Exs
            | TokenType::Length
            | TokenType::Angle
            | TokenType::Time
            | TokenType::Freq
            | TokenType::Resolution
            | TokenType::ContainerQueryLength
    )
}

/// `text` with its escapes read, as the scanner reads them into a token's text.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6
            && let Some(&(_, d)) = chars.peek()
            && d.is_ascii_hexdigit()
        {
            hex.push(d);
            chars.next();
        }
        if hex.is_empty() {
            match chars.peek() {
                Some(&(_, '\r' | '\x0c' | '\n')) | None => out.push('\\'),
                Some(&(_, d)) => {
                    out.push(d);
                    chars.next();
                }
            }
            continue;
        }
        let value = u32::from_str_radix(&hex, 16).unwrap_or(0);
        // `String.fromCharCode` keeps the low 16 bits.
        if value != 0
            && let Some(decoded) = char::from_u32(value & 0xFFFF)
        {
            out.push(decoded);
        }
        match chars.peek() {
            Some(&(_, ' ' | '\t' | '\n' | '\x0c')) => {
                chars.next();
            }
            Some(&(_, '\r')) => {
                chars.next();
                if matches!(chars.peek(), Some(&(_, '\n'))) {
                    chars.next();
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests;
