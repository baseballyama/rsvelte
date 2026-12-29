//! A `for await` of the instance script, whose head assigns once the context is back.

use oxc_allocator::TakeIn;
use oxc_ast::ast::{
    AssignmentOperator, AssignmentTarget, BindingPattern, ForOfStatement, ForStatementLeft,
    Statement, VariableDeclarationKind,
};
use oxc_ast_visit::{Visit, VisitMut};

use super::ScriptRewrite;
use super::patterns::FindsAwait;
use super::steps::assignment_target;
use crate::lower::Builder;

/// What the code around a rewrite lets it hold.
#[derive(Clone, Copy)]
pub(in crate::lower) struct Within {
    /// Whether the innermost function is async, outside any `$derived`'s argument.
    pub(super) awaits: bool,
    /// Whether any function is a generator.
    pub(super) generator: bool,
    /// Whether it is the instance script's own code, outside any function.
    pub(super) instance: bool,
}

impl Within {
    pub(super) const NONE: Self = Self {
        awaits: false,
        generator: false,
        instance: false,
    };
}

/// What a `for await` does with each value.
enum Head<'o> {
    Declare(VariableDeclarationKind, BindingPattern<'o>),
    Assign(AssignmentTarget<'o>),
}

impl<'o> ScriptRewrite<'_, 'o> {
    /// Upstream `visit_for_of_statement`: `for await (const $$value of xs) { target = $$value;
    /// … }`, unless the head only declares a name. Returns whether it rewrote the loop.
    pub(super) fn assigns_in_body(&mut self, it: &mut ForOfStatement<'o>) -> bool {
        let named = matches!(&it.left, ForStatementLeft::VariableDeclaration(d)
            if d.kind != VariableDeclarationKind::Var
                && matches!(d.declarations[0].id, BindingPattern::BindingIdentifier(_)));
        if !it.r#await || !self.within.instance || named {
            return false;
        }
        let b = self.b;
        let value = b.declarator(b.binding("$$value"), None);
        let value = oxc_ast::ast::VariableDeclaration::boxed(
            oxc_span::SPAN,
            VariableDeclarationKind::Const,
            b.vec([value]),
            false,
            b,
        );
        let left = std::mem::replace(&mut it.left, ForStatementLeft::VariableDeclaration(value));
        let head = self.head_statement(head(b, left));
        self.visit_expression(&mut it.right);
        self.visit_statement(&mut it.body);
        let body = it.body.take_in(b);
        let body = (!matches!(body, Statement::EmptyStatement(_))).then_some(body);
        it.body = b.block(std::iter::once(head).chain(body));
        true
    }

    fn head_statement(&mut self, head: Head<'o>) -> Statement<'o> {
        let b = self.b;
        let value = b.id("$$value");
        let mut target = match head {
            Head::Declare(kind, pattern) => {
                let mut statement = b.declaration(kind, [b.declarator(pattern, Some(value))]);
                self.visit_statement(&mut statement);
                return statement;
            }
            Head::Assign(target) => target,
        };
        // An `await` in the pattern stays in the function that runs the loop.
        let mut finds = FindsAwait::default();
        finds.visit_assignment_target(&target);
        if finds.0 {
            self.set_through_setters(&mut target);
            self.visit_assignment_target(&mut target);
            return b.statement(b.assign(AssignmentOperator::Assign, target, value));
        }
        let mut statement = b.statement(b.assign(AssignmentOperator::Assign, target, value));
        self.visit_statement(&mut statement);
        statement
    }
}

fn head<'o>(b: &Builder<'o>, left: ForStatementLeft<'o>) -> Head<'o> {
    match left {
        ForStatementLeft::VariableDeclaration(mut declaration) => {
            let kind = declaration.kind;
            let pattern = declaration.declarations[0].id.take_in(b);
            if kind == VariableDeclarationKind::Var {
                Head::Assign(assignment_target(b, pattern))
            } else {
                Head::Declare(kind, pattern)
            }
        }
        left => Head::Assign(left.into_assignment_target()),
    }
}
