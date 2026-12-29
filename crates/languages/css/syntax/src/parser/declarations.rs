use rsvelte_kernel::source::positions::Span;

use super::{ParseError, Parser, R, push};
use crate::syntax_tree::{Declaration, Rule};

impl Parser<'_> {
    pub(super) fn body(&mut self) -> R<(Vec<Declaration>, Vec<Rule>)> {
        let mut declarations = Vec::new();
        let mut children = Vec::new();
        loop {
            self.skip_trivia()?;
            match self.peek() {
                Some(b'}') | None => return Ok((declarations, children)),
                Some(b';') => self.position += 1,
                Some(b'@') => push(&mut children, self.at_rule()?),
                Some(_) if self.tolerant => {
                    if let Some(rule) = self.tolerant_item()? {
                        push(&mut children, rule);
                    }
                }
                Some(_) => {
                    let start = self.position;
                    let nested = self.b[self.value_end()?] == b'{';
                    if nested {
                        push(&mut children, self.style_rule()?);
                    } else {
                        let property_start = self.position;
                        while self.peek().is_some_and(|c| c != b':')
                            && self.space(self.position) == 0
                        {
                            self.position += 1;
                        }
                        let property = self.span(property_start);
                        self.skip_trivia()?;
                        if self.peek() == Some(b':') {
                            self.position += 1;
                        }
                        let colon_end = self.position;
                        self.skip_trivia()?;
                        let value_start = self.position;
                        let value_end = self.value_end()?;
                        let tokens = self.keyframe_names(property);
                        let sheet_end = std::mem::replace(&mut self.end, value_end);
                        let read = self.read_value();
                        self.end = sheet_end;
                        read?;
                        let value = self.trim(self.span(value_start));
                        if value.is_empty() && !property.text(self.source_text).starts_with("--") {
                            return Err(ParseError {
                                code: "css_empty_declaration",
                                message: "Declaration cannot be empty".to_owned(),
                                span: Span::new(start as u32, colon_end as u32),
                            });
                        }
                        push(
                            &mut declarations,
                            Declaration {
                                span: Span::new(start as u32, value.end_offset),
                                property,
                                value,
                                tokens,
                            },
                        );
                        // A property scan past the value's end leaves Svelte at a `{`.
                        if !matches!(self.peek(), Some(b';' | b'}')) {
                            return Err(self.expected_token(";"));
                        }
                    }
                }
            }
        }
    }

    /// Where Svelte ends the value that starts here: at the first `;`, `{` or `}` outside a
    /// string and a `url(...)`, whatever brackets come before it.
    fn value_end(&self) -> R<usize> {
        let mut at = self.position;
        let mut quote = None;
        let mut in_url = false;
        // The last bytes of the value as Svelte collects it, which leaves comments out.
        let mut tail = [0u8; 3];
        while at < self.end {
            let c = self.b[at];
            let read = |tail: &mut [u8; 3], c: u8| *tail = [tail[1], tail[2], c];
            match c {
                b'\\' => {
                    read(&mut tail, c);
                    at += 1;
                    if at < self.end {
                        read(&mut tail, self.b[at]);
                    }
                }
                _ if Some(c) == quote => quote = None,
                b')' => in_url = false,
                b'"' | b'\'' if quote.is_none() => quote = Some(c),
                b'(' if &tail == b"url" => in_url = true,
                b';' | b'{' | b'}' if !in_url && quote.is_none() => return Ok(at),
                b'/' if !in_url && quote.is_none() && self.b.get(at + 1) == Some(&b'*') => {
                    let Some(i) = self.source_text[at + 2..self.end].find("*/") else {
                        return Err(ParseError {
                            code: "expected_token",
                            message: "Expected token */".to_owned(),
                            span: Span::new(self.end as u32, self.end as u32),
                        });
                    };
                    at += i + 4;
                    continue;
                }
                _ => {}
            }
            if c != b'\\' {
                read(&mut tail, c);
            }
            at += 1;
        }
        Err(ParseError {
            code: "unexpected_eof",
            message: "Unexpected end of input".to_owned(),
            span: Span::new(self.end as u32, self.end as u32),
        })
    }

    /// The words Svelte reads as the names of keyframes in the value of `property`: from the
    /// character after the property's name to the first `;` or `}`, between whitespace and `,`.
    fn keyframe_names(&mut self, property: Span) -> std::ops::Range<u32> {
        let first = self.value_tokens.len() as u32;
        if crate::properties::names_keyframes(property.text(self.source_text)) {
            let mut at = property.end_offset as usize;
            at += self.source_text[at..self.end]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
            let mut start = at;
            while let Some(c) = self.source_text[at..self.end].chars().next() {
                if matches!(c, ',' | ';' | '}') || self.is_space(c) {
                    if at > start {
                        self.value_tokens.push(Span::new(start as u32, at as u32));
                    }
                    if matches!(c, ';' | '}') {
                        break;
                    }
                    start = at + c.len_utf8();
                }
                at += c.len_utf8();
            }
        }
        first..self.value_tokens.len() as u32
    }

    /// Steps over the value to its `;` or `}`, keeping its whitespace and comments.
    fn read_value(&mut self) -> R<()> {
        while let Some(c) = self.peek() {
            match c {
                _ if self.space(self.position) > 0 => self.whitespace(),
                b';' | b'}' => break,
                b'/' if self.b.get(self.position + 1) == Some(&b'*') => self.skip_trivia()?,
                b'\'' | b'"' => {
                    self.string()?;
                }
                b'(' if self.url_argument() => {}
                b'(' | b'[' => {
                    self.position += 1;
                    let close = if c == b'(' { b')' } else { b']' };
                    self.skip_balanced_until(&[close])?;
                    self.eat(close);
                }
                b'\\' => {
                    self.ident();
                }
                _ => self.position += 1,
            }
        }
        Ok(())
    }
}
