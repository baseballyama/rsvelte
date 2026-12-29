//! Values written after the values around them: the comments svelte attaches to a node and the
//! parentheses around a type, which only the whole of a JavaScript part decides.

use super::{Builder, Frame};

impl Builder {
    /// How many tokens are written.
    pub(in crate::parse) const fn len(&self) -> usize {
        self.tokens.len()
    }

    /// Opens again, after the last token, an object whose keys took it to `shape`, for more of
    /// its values; [`Self::close_reopened`] gives the shape they take it to.
    pub(in crate::parse) fn reopen(&mut self, shape: u32) {
        self.frames.push(Frame {
            at: usize::MAX,
            count: shape,
            object: true,
        });
    }

    pub(in crate::parse) fn close_reopened(&mut self) -> u32 {
        let frame = self.frames.pop().expect("an object is reopened");
        debug_assert!(
            frame.at == usize::MAX,
            "the reopened object is the last opened"
        );
        frame.count
    }

    /// Takes out the tokens written from `from` on.
    pub(in crate::parse) fn cut(&mut self, from: usize) -> Vec<u32> {
        self.tokens.split_off(from)
    }

    /// Writes `tokens`, a value taken out with [`Self::cut`].
    pub(in crate::parse) fn paste(&mut self, tokens: &[u32]) {
        self.tokens.extend_from_slice(tokens);
    }

    /// Makes the object whose token is at `at` one of `shape`.
    pub(in crate::parse) fn reshape(&mut self, at: usize, shape: u32) {
        self.tokens[at] = self.object_token(shape);
    }

    /// The token of an object of `shape`, to write before its values.
    pub(in crate::parse) fn object_of(&mut self, shape: u32) -> u32 {
        self.object_token(shape)
    }

    /// Puts each insertion's tokens before the token at its place, from `from` on: those at one
    /// place in the order of their second number.
    pub(in crate::parse) fn splice(
        &mut self,
        from: usize,
        mut insertions: Vec<(usize, u32, Vec<u32>)>,
    ) {
        if insertions.is_empty() {
            return;
        }
        insertions.sort_unstable_by_key(|&(at, order, _)| (at, order));
        let tail = self.tokens.split_off(from);
        let mut copied = from;
        for (at, _, tokens) in insertions {
            self.tokens
                .extend_from_slice(&tail[copied - from..at - from]);
            self.tokens.extend_from_slice(&tokens);
            copied = at;
        }
        self.tokens.extend_from_slice(&tail[copied - from..]);
    }
}
