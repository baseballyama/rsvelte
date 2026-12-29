//! The parentheses the tree drops: around an expression svelte reads, which it attaches comments
//! to before it takes them out, and around a type, which acorn-typescript keeps as a
//! `TSParenthesizedType` and the tree drops. In a type, parentheses wrap a type, a function type's
//! parameters or an import type's string, so a type the part's tokens enclose in `(` and `)` had
//! them.

use oxc_parser::{Kind, Token};
use rsvelte_kernel::source::tokens::Tokens;
use rsvelte_svelte_syntax::syntax_tree::TokenType;

use super::shape::{PARENTHESES, Shape, Shaped};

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

    /// The pairs of parentheses around what is at `[start, end)`, from the innermost out.
    pub(super) fn pairs(self, source: &str, mut start: u32, mut end: u32) -> Vec<[u32; 2]> {
        let mut pairs = Vec::new();
        while may_close(source, end)
            && let Some(open) = self.opening_before(start)
            && let Some(close) = self.closing_after(end)
        {
            (start, end) = (open, close);
            pairs.push([start, end]);
        }
        pairs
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

/// Whether the token after `end` may be `)`, which saves most nodes the search among the tokens: a
/// byte that starts no whitespace, comment or `)` rules it out.
fn may_close(source: &str, end: u32) -> bool {
    (source.as_bytes()[end as usize..].iter())
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| matches!(byte, b')' | b'/') || !byte.is_ascii_graphic())
}

/// Each type of `shape` in parentheses, by its order among the nodes, with the span of each pair
/// from the innermost out.
pub(super) fn parenthesized(
    shape: &Shape,
    tokens: PartTokens<'_>,
    source: &str,
) -> Vec<(u32, Vec<[u32; 2]>)> {
    let mut found = Vec::new();
    for (index, node) in shape.nodes.iter().enumerate() {
        if !is_type(node.kind) {
            continue;
        }
        let pairs = tokens.pairs(source, node.start, node.end);
        if !pairs.is_empty() {
            found.push((index as u32, pairs));
        }
    }
    found
}

/// Wraps each expression of `shape` in the parentheses it has inside `read`, what svelte read as
/// one expression.
pub(super) fn wrap_expressions(
    shape: &mut Shape,
    tokens: PartTokens<'_>,
    source: &str,
    read: oxc_span::Span,
) {
    for index in 0..shape.written() {
        let node = &shape.nodes[index];
        let parent = node.parent.map(|parent| &shape.nodes[parent as usize]);
        // Of the nodes at one span, as a chain and its member, the outermost has them.
        if is_type(node.kind)
            || matches!(node.key, "params" | "parameters" | "param")
            || parent.is_some_and(|parent| (parent.start, parent.end) == (node.start, node.end))
        {
            continue;
        }
        let mut pairs = tokens.pairs(source, node.start, node.end);
        if pairs.is_empty() {
            continue;
        }
        pairs.retain(|&[start, end]| {
            start >= read.start
                && end <= read.end
                && !parent.is_some_and(|parent| belongs_to(parent, node.key, end))
        });
        // A statement's own pair is the outermost.
        if parent.is_some_and(|parent| has_head(parent.kind, node.key)) {
            pairs.pop();
        }
        for [start, end] in pairs {
            shape.wrap(shape.outermost(index as u32), PARENTHESES, start, end);
        }
    }
}

/// Whether the parentheses that end at `end` around `parent`'s field `key` are the call's own.
fn belongs_to(parent: &Shaped, key: &str, end: u32) -> bool {
    matches!(key, "arguments" | "source") && parent.end == end
}

/// Whether a statement of `kind` has its field `key` in parentheses of its own.
fn has_head(kind: &str, key: &str) -> bool {
    matches!(
        (kind, key),
        (
            "IfStatement" | "WhileStatement" | "DoWhileStatement",
            "test"
        ) | ("SwitchStatement", "discriminant")
    )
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
