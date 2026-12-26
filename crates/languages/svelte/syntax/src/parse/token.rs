use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::positions::Span;
use rsvelte_kernel::source::tokens::Tokens;

use super::{Parser, Recording};
use crate::syntax_tree::TokenType;

impl Parser<'_, '_> {
    // Inlined, so a reading that records nothing pays a test and not a call per token.
    #[inline]
    pub(super) fn token(&mut self, kind: TokenType, start_offset: usize) {
        if self.recording != Recording::None {
            self.push_token(kind, start_offset);
        }
    }

    #[inline(never)]
    fn push_token(&mut self, kind: TokenType, start_offset: usize) {
        self.component
            .tokens
            .push(kind, Span::new(start_offset as u32, self.position as u32));
    }

    /// Text from `start_offset` to here, as the reading records it: as words and the whitespace
    /// between them, as [`split_words`] splits it, or as one token.
    pub(super) fn words(&mut self, kind: TokenType, start_offset: usize) {
        match self.recording {
            Recording::Words => {
                let text = &self.source_text[start_offset..self.position];
                split_words(text, start_offset as u32, kind, &mut self.component.tokens);
            }
            Recording::Text => {
                let text = &self.source_text[start_offset..self.position];
                let kind = if text.chars().all(is_ecmascript_whitespace) {
                    TokenType::Whitespace
                } else {
                    kind
                };
                self.push_token(kind, start_offset);
            }
            Recording::Whole => self.push_token(kind, start_offset),
            Recording::None => {}
        }
    }

    pub(super) fn eat_token(&mut self, kind: TokenType, n: usize) {
        let start_offset = self.position;
        self.position += n;
        self.token(kind, start_offset);
    }

    /// Upstream's `eat`: `word` as a prefix, so `asx` reads `as` and the whitespace after it is
    /// what fails.
    pub(super) fn eat_word(&mut self, kind: TokenType, word: &str) -> bool {
        if !self.rest().starts_with(word) {
            return false;
        }
        self.eat_token(kind, word.len());
        true
    }

    /// The tokens and comments the builder recorded for the part from `start_offset` to
    /// `end_offset`, and the whitespace between them; the parser goes on after the last of them.
    /// A comment after the part (`{a /* c */}`) is one of them.
    /// Forgets the tokens from `offset` on, for a parser that reads from there again.
    pub(super) fn rewind_tokens(&mut self, offset: u32) {
        let tokens = &mut self.component.tokens;
        let kept = tokens
            .iter()
            .rposition(|token| token.span.start_offset < offset)
            .map_or(0, |at| at + 1);
        tokens.truncate(kept);
    }

    /// [`Self::javascript_region`] of a script's `content`, or one token for a reader that takes
    /// the script's tokens and comments from its program.
    pub(super) fn script_region(&mut self, content: Span) {
        match self.recording {
            Recording::Words | Recording::Text => {
                self.javascript_region(content.start_offset, content.end_offset);
                return;
            }
            Recording::Whole => self.component.tokens.push(TokenType::Script, content),
            Recording::None => {}
        }
        self.position = content.end_offset as usize;
    }

    pub(super) fn javascript_region(&mut self, start_offset: u32, end_offset: u32) {
        let recorded = self.builder.recorded();
        let end_offset = recorded.end().map_or(end_offset, |end| end.max(end_offset));
        if self.recording == Recording::None {
            self.position = end_offset as usize;
            return;
        }
        let mut at = start_offset;
        // Each one, and the whitespace before it.
        self.component.tokens.reserve(2 * recorded.count() + 1);
        for r in recorded.iter() {
            let tokens = &mut self.component.tokens;
            tokens.push(TokenType::Whitespace, Span::new(at, r.span.start_offset));
            let kind = (r.kind).map_or(TokenType::JavaScriptComment, TokenType::JavaScript);
            tokens.push(kind, r.span);
            at = r.span.end_offset;
        }
        (self.component.tokens).push(TokenType::Whitespace, Span::new(at, end_offset));
        self.position = end_offset as usize;
    }
}

/// `text` at `start_offset` as words of `kind` and the whitespace between them, the way
/// `svelte-eslint-parser` splits `HTMLText`: a rule asks which word starts a line.
pub(crate) fn split_words(
    text: &str,
    start_offset: u32,
    kind: TokenType,
    tokens: &mut Tokens<TokenType>,
) {
    let mut at = 0;
    let mut blank = None;
    for (i, c) in text.char_indices() {
        let is_blank = is_ecmascript_whitespace(c);
        if blank != Some(is_blank) {
            push_word(tokens, blank, start_offset, at, i, kind);
            at = i;
            blank = Some(is_blank);
        }
    }
    push_word(tokens, blank, start_offset, at, text.len(), kind);
}

fn push_word(
    tokens: &mut Tokens<TokenType>,
    blank: Option<bool>,
    offset: u32,
    start: usize,
    end: usize,
    kind: TokenType,
) {
    let kind = if blank == Some(true) {
        TokenType::Whitespace
    } else {
        kind
    };
    tokens.push(kind, Span::new(offset + start as u32, offset + end as u32));
}
