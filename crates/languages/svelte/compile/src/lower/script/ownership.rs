//! Upstream `validate_mutation`: a development build checks that a component mutates only the
//! props it owns, through `$$ownership_validator.mutation(prop, path, write, line, column)`.

use oxc_allocator::{CloneIn, GetAllocator, TakeIn};
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentOperator, AwaitExpression, Expression, Function,
    MemberExpression,
};
use oxc_ast_visit::{Visit, VisitMut};
use oxc_span::GetSpan;
use oxc_syntax::scope::ScopeFlags;
use rsvelte_svelte_semantic::evaluate::Evaluator;
use rsvelte_svelte_semantic::resolve::BindingKind;

use super::ScriptRewrite;
use super::writes::mutates_signal;
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::javascript::{member_root, prop_key};

/// The arguments of the check, read before the write is rewritten.
pub(super) struct Mutation<'o> {
    prop: Expression<'o>,
    path: Vec<Expression<'o>>,
    line: u32,
    column: u32,
}

impl<'o> ScriptRewrite<'_, 'o> {
    /// The check of the write `it`, when it mutates a member of a prop.
    pub(super) fn prop_mutation(&self, it: &Expression<'o>) -> Option<Mutation<'o>> {
        let tracker = self
            .tracker
            .filter(|_| self.dev && self.target == Target::Client)?;
        if self.setter.mutation_ignored || self.ignored(it.span(), "ownership_invalid_mutation") {
            return None;
        }
        let mut left = match it {
            Expression::AssignmentExpression(assignment) => assignment.left.as_member_expression(),
            Expression::UpdateExpression(update) => update.argument.as_member_expression(),
            _ => None,
        }?;
        let b = self.b;
        let mut path = Vec::new();
        let root = loop {
            path.push(match left {
                MemberExpression::StaticMemberExpression(member) => b.string(&member.property.name),
                MemberExpression::ComputedMemberExpression(member) => match &member.expression {
                    Expression::Identifier(identifier) => self
                        .read(identifier)
                        .unwrap_or_else(|| b.id(&identifier.name)),
                    literal if literal.is_literal() => literal.clone_in(b.allocator()),
                    _ => return None,
                },
                MemberExpression::PrivateFieldExpression(_) => return None,
            });
            match left.object().get_inner_expression() {
                Expression::Identifier(identifier) => break identifier,
                object => left = object.as_member_expression()?,
            }
        };
        let symbol = self.res.symbol(root)?;
        let info = self.res.binding(symbol);
        if !matches!(
            info.kind,
            BindingKind::Property | BindingKind::BindableProperty
        ) {
            return None;
        }
        let prop = info
            .prop_key
            .and_then(|key| prop_key(b, key))
            .unwrap_or_else(|| b.string(&root.name));
        path.push(b.string(&root.name));
        path.reverse();
        tracker.mutation_validation.set(true);
        let (line, column) = tracker.locate(root.span.start);
        Some(Mutation {
            prop,
            path,
            line,
            column,
        })
    }

    /// `write`, through the check.
    pub(super) fn validated(
        &self,
        mutation: Mutation<'o>,
        write: Expression<'o>,
    ) -> Expression<'o> {
        let b = self.b;
        let callee = b.member(b.id("$$ownership_validator"), "mutation");
        b.call(
            callee,
            [
                mutation.prop,
                b.array(mutation.path),
                write,
                b.number(f64::from(mutation.line)),
                b.number(f64::from(mutation.column)),
            ],
        )
    }
}

/// Upstream `is_non_coercive_operator`: the value is assigned as it is, so a proxy may wrap it.
const fn non_coercive(operator: AssignmentOperator) -> bool {
    matches!(
        operator,
        AssignmentOperator::Assign
            | AssignmentOperator::LogicalOr
            | AssignmentOperator::LogicalAnd
            | AssignmentOperator::LogicalNullish
    )
}

impl<'o> ScriptRewrite<'_, 'o> {
    /// Upstream's development `$.assign(object, key, operator, value, location)`: a member write
    /// whose value is used warns when the value it reads back is a proxy, not what it assigned.
    pub(super) fn checked_assign(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        let tracker = self
            .tracker
            .filter(|_| self.dev && self.target == Target::Client)?;
        let Expression::AssignmentExpression(assignment) = it else {
            return None;
        };
        if !non_coercive(assignment.operator) || self.unchecked.contains(&assignment.span) {
            return None;
        }
        let member = assignment.left.as_member_expression()?;
        let root = member_root(member.object())?;
        let symbol = self.res.symbol(root)?;
        // A write through a signal or an `{#each}` item is upstream's `mutate` transform.
        if mutates_signal(self.res, self.accessors, member.object())
            || self.res.binding(symbol).kind == BindingKind::Each
            || !Evaluator::new(self.res)
                .evaluate(&assignment.right)
                .has_unknown
        {
            return None;
        }
        let b = self.b;
        let operator = assignment.operator;
        let location = tracker.locate_node(GetSpan::span(member).start);
        let lazy = operator != AssignmentOperator::Assign;
        let asynchronous = lazy && contains_await(&assignment.right);
        let member = assignment.left.take_in(b).into_member_expression();
        let (object, key) = match member {
            MemberExpression::ComputedMemberExpression(member) => {
                let member = member.unbox();
                (member.object, member.expression)
            }
            MemberExpression::StaticMemberExpression(member) => {
                let member = member.unbox();
                (member.object, b.string(&member.property.name))
            }
            MemberExpression::PrivateFieldExpression(member) => {
                let member = member.unbox();
                (member.object, b.string(&member.field.name))
            }
        };
        let mut value = assignment.right.take_in(b);
        // Upstream's `b.arrow` makes `async () => await x` into `() => x`.
        let thunk_async = if asynchronous
            && let Expression::AwaitExpression(awaited) = value.get_inner_expression_mut()
            && !contains_await(&awaited.argument)
        {
            value = awaited.argument.take_in(b);
            false
        } else {
            asynchronous
        };
        let value = match b.arrow(b.parameters([]), value) {
            Expression::ArrowFunctionExpression(mut thunk) if lazy => {
                thunk.r#async = thunk_async;
                Expression::ArrowFunctionExpression(thunk)
            }
            Expression::ArrowFunctionExpression(thunk) => thunk.unbox().body.into_expression(),
            value => value,
        };
        let method = if asynchronous {
            "assign_async"
        } else {
            "assign"
        };
        let mut call = b.runtime(
            method,
            [
                object,
                key,
                b.string(operator.as_str()),
                value,
                b.string(&location),
            ],
        );
        if asynchronous {
            call = Expression::new_await_expression(oxc_span::SPAN, call, b);
        }
        self.visit_expression(&mut call);
        Some(call)
    }
}

/// Upstream `is_expression_async`: `e` awaits outside any function of its own.
fn contains_await(e: &Expression<'_>) -> bool {
    struct Awaits(bool);
    impl<'a> Visit<'a> for Awaits {
        fn visit_await_expression(&mut self, _: &AwaitExpression<'a>) {
            self.0 = true;
        }

        fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

        fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}
    }
    let mut awaits = Awaits(false);
    awaits.visit_expression(e);
    awaits.0
}
