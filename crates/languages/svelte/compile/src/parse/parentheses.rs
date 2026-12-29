//! The parentheses around a type, which acorn-typescript keeps as a `TSParenthesizedType` and
//! the tree drops. In a type, parentheses wrap a type, a function type's parameters or an import
//! type's string, so a type the part's tokens enclose in `(` and `)` had them.

use oxc_parser::{Kind, Token};
use rsvelte_kernel::source::tokens::Tokens;
use rsvelte_svelte_syntax::syntax_tree::TokenType;

use super::shape::Shape;

/// The tokens a JavaScript part is among: its program's, or the component's.
#[derive(Clone, Copy)]
pub(super) enum PartTokens<'w> {
    Program(&'w [Token]),
    Template(&'w Tokens<TokenType>),
}

impl PartTokens<'_> {
    /// Where the token before `offset` starts, when it is `(`.
    fn opening_before(self, offset: u32) -> Option<u32> {
        match self {
            Self::Program(tokens) => {
                let before = tokens.partition_point(|token| token.end() <= offset);
                let token = tokens[..before].last()?;
                (token.kind() == Kind::LParen).then(|| token.start())
            }
            Self::Template(tokens) => {
                let token = tokens.get(tokens.before(offset)?);
                (token.kind == TokenType::JavaScript(Kind::LParen))
                    .then_some(token.span.start_offset)
            }
        }
    }

    /// Where the token at or after `offset` ends, when it is `)`.
    fn closing_after(self, offset: u32) -> Option<u32> {
        match self {
            Self::Program(tokens) => {
                let token = tokens.get(tokens.partition_point(|token| token.start() < offset))?;
                (token.kind() == Kind::RParen).then(|| token.end())
            }
            Self::Template(tokens) => {
                let token = tokens.get(tokens.after(offset)?);
                (token.kind == TokenType::JavaScript(Kind::RParen)).then_some(token.span.end_offset)
            }
        }
    }

    /// Where the first token at or after `offset` starts.
    pub(super) fn next_start(self, offset: u32) -> Option<u32> {
        match self {
            Self::Program(tokens) => {
                let at = tokens.partition_point(|token| token.start() < offset);
                tokens.get(at).map(Token::start)
            }
            Self::Template(tokens) => {
                (tokens.after(offset)).map(|token| tokens.get(token).span.start_offset)
            }
        }
    }
}

/// Each type of `shape` in parentheses, by its order among the nodes, with the span of each pair
/// from the innermost out.
pub(super) fn parenthesized(shape: &Shape, tokens: PartTokens<'_>) -> Vec<(u32, Vec<[u32; 2]>)> {
    let mut found = Vec::new();
    for (index, node) in shape.nodes.iter().enumerate() {
        if !is_type(node.kind) {
            continue;
        }
        let mut pairs = Vec::new();
        let (mut start, mut end) = (node.start, node.end);
        while let Some(open) = tokens.opening_before(start)
            && let Some(close) = tokens.closing_after(end)
        {
            (start, end) = (open, close);
            pairs.push([start, end]);
        }
        if !pairs.is_empty() {
            found.push((index as u32, pairs));
        }
    }
    found
}

/// Whether a node of `kind` is a type.
fn is_type(kind: &str) -> bool {
    kind.starts_with("TS")
        && (kind.ends_with("Type")
            || kind.ends_with("Keyword")
            || matches!(
                kind,
                "TSTypeReference"
                    | "TSTypeQuery"
                    | "TSTypeOperator"
                    | "TSTypeLiteral"
                    | "TSTypePredicate"
            ))
}

#[cfg(test)]
mod tests;
