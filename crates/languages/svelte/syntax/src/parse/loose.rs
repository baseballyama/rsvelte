//! What upstream's loose parser, for an editor, reads where the compiler's raises an error.

use super::{Close, Parser};

impl Parser<'_, '_> {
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
}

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
