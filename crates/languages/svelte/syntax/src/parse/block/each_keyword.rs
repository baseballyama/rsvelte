//! The `as` an `{#each}` block goes on from where its expression does not parse.

use rsvelte_kernel::source::characters::is_ecmascript_whitespace;

use super::super::Parser;
use super::super::identifier::is_identifier_continue;

impl Parser<'_, '_> {
    /// The offset of the last `as` before `end` of the expression at `start` that failed there, if
    /// what does not parse is its type: `{#each x as { y = z }}` goes on from it, and
    /// `{#each x as T, y +}` does not, since the expression up to the comma parses. `mark` is
    /// what was read before the expression.
    #[cold]
    pub(super) fn each_keyword(&mut self, start: usize, mark: usize, end: usize) -> Option<usize> {
        let keyword = start + last_as(&self.source_text[start..end])?;
        let source_type = self.source_type();
        let parses = commas(&self.source_text[keyword..end]).any(|comma| {
            let limit = (keyword + comma) as u32;
            let read = (self.builder).read_expression_before(start as u32, limit, source_type);
            self.builder.rewind(mark);
            read.is_ok()
        });
        (!parses).then_some(keyword)
    }
}

/// The offset of the last `as` keyword in `s` that has whitespace before it.
fn last_as(s: &str) -> Option<usize> {
    s.rmatch_indices("as").map(|(i, _)| i).find(|&i| {
        i > 0
            && s[..i].ends_with(is_ecmascript_whitespace)
            && !s[i + 2..]
                .chars()
                .next()
                .is_some_and(is_identifier_continue)
    })
}

/// The offsets of the commas in `s` outside parentheses, square brackets and braces.
fn commas(s: &str) -> impl Iterator<Item = usize> {
    let mut depth = 0_i32;
    s.bytes().enumerate().filter_map(move |(at, byte)| {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        (depth <= 0 && byte == b',').then_some(at)
    })
}
