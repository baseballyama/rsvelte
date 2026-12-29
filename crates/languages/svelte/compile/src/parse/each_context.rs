//! In a TypeScript component, acorn-typescript reads `{#each a ?? b as item}` as
//! `a ?? (b as item)`. svelte takes the assertion back out and sets the expression's `end` again,
//! but the `loc` of the expression and the `end` and `loc` of each node between it and the
//! assertion still end at the type.

use oxc_ast::ast::{BindingPattern, Expression};
use oxc_span::GetSpan;
use oxc_syntax::precedence::{GetPrecedence, Precedence};

/// The nodes that end where acorn-typescript's type ends.
pub(super) struct Stretch {
    /// The start of each such node, the expression's first.
    pub(super) starts: Vec<u32>,
    /// Where they end in the tree, in bytes.
    pub(super) from: u32,
    /// The expression's `end` as svelte sets it again: at the end of the operand the assertion
    /// took, without its parentheses.
    pub(super) root_end: u32,
    /// Where acorn-typescript ends them: at the end of the context it read as a type.
    pub(super) to: u32,
}

/// The nodes of `expression` that acorn-typescript ends at the `context` after its `as`, if it
/// reads the context as a type.
pub(super) fn stretch(
    source: &str,
    expression: &Expression<'_>,
    context: &BindingPattern<'_>,
) -> Option<Stretch> {
    if !reads_as_type(context) {
        return None;
    }
    let mut starts = Vec::new();
    let mut node = expression;
    // `as` binds as tightly as `<`, so it takes the right operand of anything looser, or a
    // parenthesized one whole.
    while !parenthesized(source, node.span().end)
        && let Some(right) = looser_than_as(node)
    {
        starts.push(node.span().start);
        node = right;
    }
    if starts.is_empty() {
        return None;
    }
    Some(Stretch {
        starts,
        from: expression.span().end,
        root_end: node.span().end,
        to: context.span().end,
    })
}

/// Whether a `)` follows `end`, past blanks and comments: the tree keeps no parentheses.
fn parenthesized(source: &str, end: u32) -> bool {
    let mut rest = &source[end as usize..];
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("/*") {
            rest = after.split_once("*/").map_or("", |(_, after)| after);
        } else if let Some(after) = rest.strip_prefix("//") {
            rest = after.split_once('\n').map_or("", |(_, after)| after);
        } else {
            return rest.starts_with(')');
        }
    }
}

/// The operand after `node`'s operator, when `node` binds more loosely than `as`.
fn looser_than_as<'e, 'a>(node: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
    match node {
        Expression::LogicalExpression(e) => Some(&e.right),
        Expression::BinaryExpression(e) if e.operator.precedence() < Precedence::Compare => {
            Some(&e.right)
        }
        Expression::ConditionalExpression(e) => Some(&e.alternate),
        Expression::AssignmentExpression(e) => Some(&e.right),
        Expression::ArrowFunctionExpression(e) => e.get_expression(),
        _ => None,
    }
}

/// Whether acorn-typescript reads `pattern` as a type: a name is a type reference, and an array
/// or object pattern without defaults, holes or an object rest is a tuple or a type literal.
fn reads_as_type(pattern: &BindingPattern<'_>) -> bool {
    match pattern {
        BindingPattern::BindingIdentifier(_) => true,
        BindingPattern::ArrayPattern(array) => {
            array
                .elements
                .iter()
                .all(|e| e.as_binding_pattern().is_some_and(reads_as_type))
                && array
                    .rest
                    .as_ref()
                    .is_none_or(|rest| reads_as_type(&rest.argument))
        }
        BindingPattern::ObjectPattern(object) => {
            object.rest.is_none() && object.properties.iter().all(|p| reads_as_type(&p.value))
        }
        BindingPattern::AssignmentPattern(_) => false,
    }
}
