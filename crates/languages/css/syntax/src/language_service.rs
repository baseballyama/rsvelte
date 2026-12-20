//! The tokens of a declaration's value as `vscode-css-languageservice` 6.3.10 scans them, which
//! the official Svelte language server's CSS features parse.
//!
//! Whitespace and comments are no tokens; a gap between two tokens stands for them.

use rsvelte_kernel::source::positions::Span;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ident,
    AtKeyword,
    /// `#` and a name.
    Hash,
    String,
    /// A string a line break ends.
    BadString,
    /// The argument of `url(…)` without quotes.
    UnquotedString,
    Number,
    Percentage,
    /// A number and a unit.
    Dimension,
    Exclamation,
    Comma,
    Colon,
    Semicolon,
    ParenL,
    ParenR,
    BracketL,
    BracketR,
    CurlyL,
    CurlyR,
    /// `~=`, `|=`, `^=`, `$=` or `*=`.
    Matcher,
    /// Any other character.
    Delim(char),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}

/// The tokens of `span` in `source`.
#[must_use]
pub fn tokens(source: &str, span: Span) -> Vec<Token> {
    let mut scanner = Scanner {
        b: source.as_bytes(),
        source,
        position: span.start_offset as usize,
        end: span.end_offset as usize,
    };
    let mut out = Vec::new();
    while let Some(token) = scanner.next() {
        let after_url = matches!(out.as_slice(), [.., url, open]
            if is_url(url, source) && open.kind == Kind::ParenL
                && open.span.start_offset == url.span.end_offset);
        let token = if after_url && !matches!(token.kind, Kind::String | Kind::BadString) {
            scanner.position = token.span.start_offset as usize;
            scanner.unquoted().unwrap_or(token)
        } else {
            token
        };
        out.push(token);
    }
    out
}

fn is_url(token: &Token, source: &str) -> bool {
    let text = token.span.text(source);
    token.kind == Kind::Ident
        && (text.eq_ignore_ascii_case("url") || text.eq_ignore_ascii_case("url-prefix"))
}

struct Scanner<'a> {
    b: &'a [u8],
    source: &'a str,
    position: usize,
    end: usize,
}

impl Scanner<'_> {
    fn peek(&self, ahead: usize) -> Option<u8> {
        let at = self.position + ahead;
        (at < self.end).then(|| self.b[at])
    }

    const fn token(&self, kind: Kind, start: usize) -> Token {
        Token {
            kind,
            span: Span::new(start as u32, self.position as u32),
        }
    }

    fn next(&mut self) -> Option<Token> {
        self.trivia();
        let start = self.position;
        let first = self.peek(0)?;
        if self.ident() {
            return Some(self.token(Kind::Ident, start));
        }
        if matches!(first, b'@' | b'#') {
            self.position += 1;
            let kind = match (self.name(), first) {
                (true, b'@') => Kind::AtKeyword,
                (true, _) => Kind::Hash,
                (false, _) => Kind::Delim(char::from(first)),
            };
            return Some(self.token(kind, start));
        }
        if first == b'!' {
            self.position += 1;
            return Some(self.token(Kind::Exclamation, start));
        }
        if self.number() {
            let kind = if self.peek(0) == Some(b'%') {
                self.position += 1;
                Kind::Percentage
            } else if self.ident() {
                Kind::Dimension
            } else {
                Kind::Number
            };
            return Some(self.token(kind, start));
        }
        if matches!(first, b'"' | b'\'') {
            let kind = self.string(first);
            return Some(self.token(kind, start));
        }
        let single = match first {
            b',' => Some(Kind::Comma),
            b':' => Some(Kind::Colon),
            b';' => Some(Kind::Semicolon),
            b'(' => Some(Kind::ParenL),
            b')' => Some(Kind::ParenR),
            b'[' => Some(Kind::BracketL),
            b']' => Some(Kind::BracketR),
            b'{' => Some(Kind::CurlyL),
            b'}' => Some(Kind::CurlyR),
            b'~' | b'|' | b'^' | b'$' | b'*' if self.peek(1) == Some(b'=') => {
                self.position += 1;
                Some(Kind::Matcher)
            }
            _ => None,
        };
        let kind = single.unwrap_or_else(|| {
            let c = self.source[self.position..].chars().next().unwrap_or('\0');
            self.position += c.len_utf8() - 1;
            Kind::Delim(c)
        });
        self.position += 1;
        Some(self.token(kind, start))
    }

    /// Skips whitespace and comments.
    fn trivia(&mut self) {
        loop {
            match self.peek(0) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') => self.position += 1,
                Some(b'/') if self.peek(1) == Some(b'*') => {
                    let rest = &self.source[self.position + 2..self.end];
                    self.position = rest
                        .find("*/")
                        .map_or(self.end, |at| self.position + at + 4);
                }
                _ => return,
            }
        }
    }

    /// An identifier: `--`, or an optional `-` and a first character, then name characters.
    fn ident(&mut self) -> bool {
        let start = self.position;
        if self.peek(0) == Some(b'-') {
            self.position += 1;
            if self.peek(0) == Some(b'-') {
                self.position += 1;
            } else if !self.first_char() && !self.escape() {
                self.position = start;
                return false;
            }
        } else if !self.first_char() && !self.escape() {
            return false;
        }
        while self.name_char() || self.escape() {}
        true
    }

    /// One or more name characters, as after `#` or `@`.
    fn name(&mut self) -> bool {
        let start = self.position;
        while self.name_char() || self.escape() {}
        self.position > start
    }

    fn first_char(&mut self) -> bool {
        match self.peek(0) {
            Some(c) if c == b'_' || c.is_ascii_alphabetic() => {
                self.position += 1;
                true
            }
            Some(c) if c >= 0x80 => {
                self.position += self.source[self.position..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
                true
            }
            _ => false,
        }
    }

    fn name_char(&mut self) -> bool {
        if self.first_char() {
            return true;
        }
        if self
            .peek(0)
            .is_some_and(|c| c == b'-' || c.is_ascii_digit())
        {
            self.position += 1;
            return true;
        }
        false
    }

    /// A `\` and up to six hex digits and a space, or a `\` and any character but a line break.
    fn escape(&mut self) -> bool {
        if self.peek(0) != Some(b'\\') {
            return false;
        }
        let hex = (1..=6)
            .take_while(|&at| self.peek(at).is_some_and(|c| c.is_ascii_hexdigit()))
            .count();
        if hex > 0 {
            self.position += 1 + hex;
            if self
                .peek(0)
                .is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r'))
            {
                self.position += 1;
            }
            return true;
        }
        match self.peek(1) {
            Some(b'\n' | b'\r' | b'\x0c') | None => false,
            Some(_) => {
                self.position += 1;
                self.first_char() || {
                    self.position += 1;
                    true
                }
            }
        }
    }

    /// An optional sign, then digits with a `.` among them, or a `.` and digits.
    fn number(&mut self) -> bool {
        let sign = usize::from(matches!(self.peek(0), Some(b'+' | b'-')));
        let dot = usize::from(self.peek(sign) == Some(b'.'));
        if !self.peek(sign + dot).is_some_and(|c| c.is_ascii_digit()) {
            return false;
        }
        self.position += sign + dot + 1;
        while self
            .peek(0)
            .is_some_and(|c| c.is_ascii_digit() || (dot == 0 && c == b'.'))
        {
            self.position += 1;
        }
        true
    }

    fn string(&mut self, quote: u8) -> Kind {
        self.position += 1;
        while let Some(c) = self.peek(0) {
            match c {
                c if c == quote => {
                    self.position += 1;
                    return Kind::String;
                }
                b'\\' => self.position += 1 + usize::from(self.peek(1).is_some()),
                b'\n' | b'\r' | b'\x0c' => return Kind::BadString,
                _ => self.position += 1,
            }
        }
        Kind::String
    }

    /// The argument of `url(…)` without quotes, up to a space, a quote or a parenthesis.
    fn unquoted(&mut self) -> Option<Token> {
        let start = self.position;
        while let Some(c) = self.peek(0) {
            match c {
                b'\\' => {
                    if !self.escape() {
                        self.position += 1;
                    }
                }
                b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'"' | b'\'' | b'(' | b')' => break,
                _ => {
                    self.position += self.source[self.position..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                }
            }
        }
        (self.position > start).then(|| self.token(Kind::UnquotedString, start))
    }
}

#[cfg(test)]
mod tests;
