//! The pair TypeScript's `parenthesizeExpressionForNoAsi` (`src/compiler/emitter.ts`) puts back
//! around the operand of a `return`, a `throw` or a `yield`, where a comment it writes would end
//! the line after the keyword and end the statement there.

use oxc_allocator::ArenaVec;
use oxc_ast::Comment;
use oxc_ast::ast::{ChainElement, Expression, ParenthesizedExpression};
use oxc_span::{GetSpan, Span};
use oxc_syntax::line_terminator::is_line_terminator;

use super::is_assertion;

/// The source and its comments, in order.
pub(super) struct NoAsi<'a> {
    pub(super) source_text: &'a str,
    pub(super) comments: ArenaVec<'a, Comment>,
}

impl NoAsi<'_> {
    /// Where the pair starts that TypeScript keeps on the leftmost path of `operand`, the path its
    /// first token is on: the first pair it drops around an assertion that a comment ending in a
    /// line break opens, as `willEmitLeadingNewLine` reads it.
    pub(super) fn kept_pair(&self, operand: &Expression<'_>) -> Option<u32> {
        let next = match operand {
            Expression::ParenthesizedExpression(pair) => {
                if !is_assertion(pair.expression.without_parentheses()) {
                    return None;
                }
                if self.opens_with_line_break(pair) {
                    return Some(pair.span.start);
                }
                &pair.expression
            }
            Expression::CallExpression(call) => &call.callee,
            Expression::TaggedTemplateExpression(tagged) => &tagged.tag,
            Expression::BinaryExpression(binary) => &binary.left,
            Expression::LogicalExpression(logical) => &logical.left,
            Expression::SequenceExpression(sequence) => &sequence.expressions[0],
            Expression::ConditionalExpression(conditional) => &conditional.test,
            Expression::TSAsExpression(e) => &e.expression,
            Expression::TSSatisfiesExpression(e) => &e.expression,
            Expression::TSNonNullExpression(e) => &e.expression,
            Expression::UpdateExpression(update) if !update.prefix => {
                update.argument.as_member_expression()?.object()
            }
            Expression::AssignmentExpression(assignment) => {
                assignment.left.as_member_expression()?.object()
            }
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::CallExpression(call) => &call.callee,
                ChainElement::TSNonNullExpression(e) => &e.expression,
                element => element.as_member_expression()?.object(),
            },
            e => e.as_member_expression()?.object(),
        };
        self.kept_pair(next)
    }

    /// Between `pair`'s `(` and the expression in it, a line comment or a comment on a later line:
    /// TypeScript reads the comments on the line of the `(` as trailing ones, of which only a line
    /// comment ends a line, and every later one as leading the expression in the pair.
    fn opens_with_line_break(&self, pair: &ParenthesizedExpression<'_>) -> bool {
        let start = pair.span.start + 1;
        let end = pair.expression.without_parentheses().span().start;
        let first = self.comments.partition_point(|c| c.span.start < start);
        let mut from = start;
        let mut later_line = false;
        for comment in self.comments[first..]
            .iter()
            .take_while(|c| c.span.end <= end)
        {
            // A line break inside a block comment does not start a line for TypeScript.
            later_line |= self.has_line_break(Span::new(from, comment.span.start));
            if later_line || comment.is_line() {
                return true;
            }
            from = comment.span.end;
        }
        false
    }

    fn has_line_break(&self, span: Span) -> bool {
        (self.source_text.get(span.start as usize..span.end as usize))
            .is_some_and(|text| text.chars().any(is_line_terminator))
    }
}
