use oxc_ast::ast::Comment;
use oxc_parser::{Kind, Token};
use rsvelte_kernel::source::positions::Span;

/// A token or a comment of the part a [`super::TreeBuilder`] read last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recorded {
    /// The token's kind; `None` for a comment.
    pub kind: Option<Kind>,
    pub span: Span,
}

/// The tokens and comments of the part a [`super::TreeBuilder`] read last, where oxc left them in
/// the arena, `shift` bytes before the document's.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    pub(super) tokens: &'a [Token],
    pub(super) comments: &'a [Comment],
    pub(super) shift: u32,
}

impl<'a> Part<'a> {
    /// The tokens and comments in document order.
    pub fn iter(self) -> impl Iterator<Item = Recorded> + 'a {
        let shift = self.shift;
        let (mut tokens, mut comments) = (self.tokens.iter(), self.comments.iter());
        let (mut token, mut comment) = (tokens.next(), comments.next());
        std::iter::from_fn(move || match (token, comment) {
            (Some(t), Some(c)) if c.span.start < t.start() => {
                comment = comments.next();
                Some(Recorded {
                    kind: None,
                    span: shifted(c.span.start, c.span.end, shift),
                })
            }
            (Some(t), _) => {
                token = tokens.next();
                Some(Recorded {
                    kind: Some(t.kind()),
                    span: shifted(t.start(), t.end(), shift),
                })
            }
            (None, Some(c)) => {
                comment = comments.next();
                Some(Recorded {
                    kind: None,
                    span: shifted(c.span.start, c.span.end, shift),
                })
            }
            (None, None) => None,
        })
    }

    /// How many tokens and comments there are.
    #[must_use]
    pub const fn count(self) -> usize {
        self.tokens.len() + self.comments.len()
    }

    /// Where the last of them ends.
    #[must_use]
    pub fn end(self) -> Option<u32> {
        let token = self.tokens.last().map(Token::end);
        let comment = self.comments.last().map(|comment| comment.span.end);
        token.max(comment).map(|end| end + self.shift)
    }
}

const fn shifted(start: u32, end: u32, shift: u32) -> Span {
    Span::new(start + shift, end + shift)
}
