//! What rendering waits for: the renderer writes what follows into a child of its own, and
//! keeps the order of the markup.

use oxc_ast::ast::{BindingPattern, Expression, Statement};
use oxc_span::SPAN;
use rsvelte_typescript_tree::ExpressionIdentifier;

use super::ServerCompilationContext;
use crate::lower::async_arrow::{Body, async_arrow, awaits};
use crate::lower::suspension::{Blockers, Suspension};

/// Upstream `PromiseOptimiser`: the awaited values of one element or tag, which resolve
/// together before it renders, and the promises it waits for.
#[derive(Default)]
pub(super) struct Promises<'o> {
    values: Vec<Expression<'o>>,
    pub(super) blockers: Blockers,
}

impl Promises<'_> {
    pub(super) const fn is_async(&self) -> bool {
        !self.values.is_empty() || !self.blockers.is_empty()
    }
}

/// Whether the client finds a child's content between a block's comments.
#[derive(Clone, Copy)]
pub(super) enum Child {
    Block,
    Inline,
}

impl<'o> ServerCompilationContext<'_, 'o> {
    pub(super) fn suspension(&self, e: ExpressionIdentifier) -> Suspension {
        self.waits.of(e)
    }

    /// The template expression `e`, or the name of its value among `promises` when it awaits.
    pub(super) fn promised(
        &self,
        e: ExpressionIdentifier,
        promises: &mut Promises<'o>,
    ) -> Expression<'o> {
        self.promise(self.expression(e), &self.suspension(e), promises)
    }

    /// [`Self::promised`] of a `value` already lowered.
    pub(super) fn promise(
        &self,
        value: Expression<'o>,
        suspension: &Suspension,
        promises: &mut Promises<'o>,
    ) -> Expression<'o> {
        promises.blockers.extend(&suspension.blockers);
        if !suspension.awaits {
            return value;
        }
        promises.values.push(value);
        self.b.id(&value_name(promises.values.len() - 1))
    }

    /// `statements`, once `promises` resolve.
    pub(super) fn after_promises(
        &self,
        promises: Promises<'o>,
        child: Child,
        statements: impl IntoIterator<Item = Statement<'o>>,
    ) -> impl Iterator<Item = Statement<'o>> {
        let Promises { values, blockers } = promises;
        let suspension = Suspension {
            awaits: !values.is_empty(),
            blockers,
        };
        let statements = self.resolved(values).into_iter().chain(statements);
        self.suspended(&suspension, child, statements)
    }

    /// `const $$0 = await a;` or `const [$$0, $$1] = await Promise.all([a, b]);`
    fn resolved(&self, mut values: Vec<Expression<'o>>) -> Option<Statement<'o>> {
        let b = self.b;
        if values.len() < 2 {
            return values.pop().map(|value| b.const_(&value_name(0), value));
        }
        let names = (0..values.len()).map(|index| b.binding(&value_name(index)).into());
        let names = BindingPattern::new_array_pattern(SPAN, b.vec(names), None, b);
        let promises = values.into_iter().map(|value| match value {
            Expression::AwaitExpression(awaited) if !awaits(&awaited.argument) => {
                awaited.unbox().argument
            }
            value => self.promise_of(value),
        });
        let all = b.call(b.member(b.id("Promise"), "all"), [b.array(promises)]);
        let all = Expression::new_await_expression(SPAN, all, b);
        let kind = oxc_ast::ast::VariableDeclarationKind::Const;
        Some(b.declaration(kind, [b.declarator(names, Some(all))]))
    }

    /// The promise of a `value` that awaits.
    pub(super) fn promise_of(&self, value: Expression<'o>) -> Expression<'o> {
        let b = self.b;
        b.call(
            async_arrow(b, b.parameters([]), Body::Expression(value)),
            [],
        )
    }

    /// Upstream `create_child` and `create_child_block`: `statements` as they are, or rendered
    /// in a child when they wait.
    pub(super) fn suspended<S: IntoIterator<Item = Statement<'o>>>(
        &self,
        suspension: &Suspension,
        child: Child,
        statements: S,
    ) -> impl Iterator<Item = Statement<'o>> + use<'o, S> {
        // Most markup waits for nothing, so its statements pass through without a list.
        let (at_once, later) = if suspension.is_async() {
            (None, Some(statements))
        } else {
            (Some(statements), None)
        };
        let later = later.map(|statements| {
            let b = self.b;
            let parameters = b.parameters(["$$renderer"]);
            let render = if suspension.awaits {
                async_arrow(b, parameters, Body::Block(statements.into_iter().collect()))
            } else {
                b.arrow_block(parameters, statements, false)
            };
            self.child(&suspension.blockers, child, render)
        });
        at_once.into_iter().flatten().chain(later)
    }

    /// The renderer's call of `render` in a child, once `blockers` resolve.
    pub(super) fn child(
        &self,
        blockers: &Blockers,
        child: Child,
        render: Expression<'o>,
    ) -> Statement<'o> {
        let b = self.b;
        let method = |name| b.member(b.id("$$renderer"), name);
        let (at_once, after) = match child {
            Child::Block => ("child_block", "async_block"),
            Child::Inline => ("child", "async"),
        };
        b.statement(if blockers.is_empty() {
            b.call(method(at_once), [render])
        } else {
            b.call(method(after), [self.waits.array(b, blockers), render])
        })
    }
}

/// The name of the awaited value at `index`.
fn value_name(index: usize) -> String {
    format!("$${index}")
}
