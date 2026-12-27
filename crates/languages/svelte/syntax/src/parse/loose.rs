//! What upstream's loose parser, for an editor, reads where the compiler's raises an error.

use oxc_ast::ast::Expression;
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;

use super::{Close, Parser};
use crate::syntax_tree::TokenType;

impl<'a> Parser<'a, '_> {
    /// An element or block that ends here, at its own tag.
    pub(super) const fn close_here(&self) -> Close {
        Close {
            end: self.position as u32,
            left_open: false,
        }
    }

    /// Where upstream's loose parser ends the element or block being read when what is here does
    /// not close it: the end of the component, the end tag of an ancestor element, or the
    /// closing tag `{/…}` of an ancestor block.
    pub(super) fn implicit_close(&self) -> Option<Close> {
        if self.rest().is_empty() {
            let end = self.source_text.len() as u32;
            return Some(Close {
                end,
                left_open: true,
            });
        }
        let end = if self.rest().starts_with("</") {
            self.position as u32
        } else if self.at_block_close() {
            // Upstream ends it before the `/`.
            self.sigil().start_offset - 1
        } else {
            return None;
        };
        Some(Close {
            end,
            left_open: false,
        })
    }

    /// The loose parser's expression from `start` to the space before a keyword, at `end`, which
    /// the expression first took in.
    pub(super) fn unread_before(&self, start: u32, end: u32) -> Expression<'a> {
        // Upstream's starts after its end where nothing is before the keyword.
        let start = if self.editor() { start.min(end) } else { start };
        let span = oxc_span::Span::new(start, end);
        Expression::new_identifier(span, "", &self.builder.nodes())
    }

    /// Reads past a `{#…`, `{:…`, `{/…` or `{@…` here whose word is still being typed, for an
    /// editor.
    pub(super) fn unfinished_tag(&mut self) -> bool {
        if !self.editor() {
            return false;
        }
        let Some(inner) = self.block_sigil() else {
            return false;
        };
        let Some((_, words)) = WORDS
            .iter()
            .find(|(sigil, _)| inner.as_bytes().first() == Some(sigil))
        else {
            return false;
        };
        let after = &inner[1..];
        let word = &after[..word_len(after)];
        let next = after[word.len()..].chars().next();
        // A `/*` or `//` is a comment in an expression.
        let comment = inner.starts_with('/') && matches!(next, Some('/' | '*')) && word.is_empty();
        let ended = match next {
            // These take nothing after their word.
            Some('}') => inner.starts_with([':', '/']) || word == "debug",
            Some(c) => is_ecmascript_whitespace(c),
            None => false,
        };
        if comment || (ended && words.contains(&word)) {
            return false;
        }
        self.pass_tag();
        true
    }

    /// Reads past the `{`, the sigil and the word here, and a `}` after them.
    pub(super) fn pass_tag(&mut self) {
        let sigil = self.sigil().start_offset as usize;
        let end = sigil + 1 + word_len(&self.source_text[sigil + 1..]);
        if sigil > self.position + 1 {
            self.eat_token(TokenType::MustacheOpen, 1);
            self.skip_ws();
        }
        self.eat_token(TokenType::BlockOpen, end - self.position);
        if super::whitespace::trim_whitespace_start(self.rest()).starts_with('}') {
            self.skip_ws();
            self.eat_token(TokenType::MustacheClose, 1);
        }
    }
}

fn word_len(text: &str) -> usize {
    (text.bytes()).take_while(u8::is_ascii_alphanumeric).count()
}

/// The words that go on from each sigil of a block or a tag.
const WORDS: [(u8, &[&str]); 4] = [
    (b'#', &["if", "each", "await", "key", "snippet"]),
    (b':', &["else", "then", "catch"]),
    (b'/', &["if", "each", "await", "key", "snippet"]),
    (b'@', &["html", "render", "const", "debug", "attach"]),
];

/// Upstream's `find_matching_bracket`: the bracket that closes `open`, from `start` on, past
/// strings, comments and regular expressions. Brackets of other kinds do not count.
pub(super) fn find_matching_bracket(source: &str, start: usize, open: u8) -> Option<usize> {
    let close = match open {
        b'{' => b'}',
        b'(' => b')',
        _ => b']',
    };
    let b = source.as_bytes();
    let mut depth = 1;
    let mut i = start;
    while i < b.len() {
        match b[i] {
            quote @ (b'\'' | b'"' | b'`') => {
                // Only a template literal goes on past the end of the line.
                let line_end = if quote == b'`' {
                    b.len()
                } else {
                    memchr(b'\n', b, i + 1).unwrap_or(b.len())
                };
                i = unescaped(&b[..line_end], i + 1, quote)? + 1;
            }
            b'/' => match b.get(i + 1) {
                None => i += 1,
                Some(b'/') => i = memchr(b'\n', b, i + 1)? + 1,
                Some(b'*') => i = find(b, i + 1, b"*/")? + 2,
                Some(_) => {
                    let slash = unescaped(b, i + 1, b'/');
                    let line_end = unescaped(b, i + 1, b'\n');
                    i = match slash {
                        Some(slash) if line_end.is_none_or(|end| slash < end) => slash + 1,
                        _ => i + 1,
                    };
                }
            },
            c => {
                if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                i += 1;
            }
        }
    }
    None
}

/// The first `c` at or after `from` that an odd number of backslashes does not escape.
fn unescaped(b: &[u8], from: usize, c: u8) -> Option<usize> {
    let mut i = from;
    loop {
        let found = memchr(c, b, i)?;
        let backslashes = b[..found].iter().rev().take_while(|&&b| b == b'\\').count();
        if backslashes % 2 == 0 {
            return Some(found);
        }
        i = found + 1;
    }
}

fn memchr(c: u8, b: &[u8], from: usize) -> Option<usize> {
    b.get(from..)?
        .iter()
        .position(|&x| x == c)
        .map(|at| from + at)
}

fn find(b: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    b.get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| from + at)
}

#[cfg(test)]
mod tests;
