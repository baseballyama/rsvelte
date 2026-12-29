use rsvelte_kernel::source::positions::Span;

use super::Parser;

impl Parser<'_> {
    /// At the `(` of a `url(`, steps past where Svelte's `read_value` ends it: the first
    /// unescaped `)`, even one in quotes, then past any quote left open.
    pub(super) fn url_argument(&mut self) -> bool {
        let mut name_end = self.position;
        for comment in self.comments.iter().rev() {
            if comment.end_offset as usize != name_end {
                break;
            }
            name_end = comment.start_offset as usize;
        }
        if !self.b[name_end.saturating_sub(3)..name_end].eq_ignore_ascii_case(b"url") {
            return false;
        }
        let mut quote = None;
        let mut closed = false;
        let mut at = self.position + 1;
        while at < self.end {
            let c = self.b[at];
            at += 1;
            match c {
                b'\\' => at += 1,
                _ if Some(c) == quote => quote = None,
                b')' => closed = true,
                b'"' | b'\'' if quote.is_none() => quote = Some(c),
                _ => {}
            }
            if closed && quote.is_none() {
                break;
            }
        }
        let end = at.min(self.end);
        // Svelte escapes every `*/` of an unused rule, and none of these closes a comment.
        for i in self.position + 1..end.saturating_sub(1) {
            if self.b[i] == b'*' && self.b[i + 1] == b'/' {
                self.comment_closers
                    .push(Span::new(i as u32 + 1, i as u32 + 2));
            }
        }
        self.position = end;
        true
    }
}
