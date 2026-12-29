//! The `as` assertion upstream's TypeScript parser reads on an `{#each}` block's context.

use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::ExpressionIdentifier;

/// An assertion upstream's parser read on an `{#each}` context and took back out.
///
/// In a TypeScript component it reads `{#each a ?? b as item}` as `a ?? (b as item)`, which
/// leaves the positions of the expression's nodes around `b` ending at the context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EachAssertion {
    /// The `{#each}` expression, read again without the assertion.
    pub expression: ExpressionIdentifier,
    /// What the assertion asserted, without its parentheses.
    pub operand: Span,
    /// Where the assertion ended: at the end of the context, read as a type.
    pub end: u32,
}
