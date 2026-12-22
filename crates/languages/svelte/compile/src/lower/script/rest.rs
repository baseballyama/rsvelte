//! The rest props a client reads through `$$props`, and the writes that hold them.

use oxc_allocator::GetAllocator;
use oxc_ast::ast::{Expression, MemberExpression, SimpleAssignmentTarget};
use oxc_ast_visit::VisitMut;
use oxc_semantic::{ReferenceId, SymbolId};
use rsvelte_svelte_semantic::resolve::BindingKind;
use rsvelte_typescript_compile::strip::Strip;

use super::ScriptRewrite;
use crate::input::Target;

impl<'o> ScriptRewrite<'_, 'o> {
    /// Upstream's client `Identifier` visitor of a rest prop: `rest.key` that no write holds
    /// reads `$$props.key`.
    pub(super) fn reads_rest_prop(&self, object: &Expression<'_>, key: &str) -> bool {
        self.rest_prop(object).is_some_and(|(rest, symbol)| {
            !self.held.contains(&rest) && !crate::lower::rest_reads::excludes(self.res, symbol, key)
        })
    }

    /// The reference and the symbol of `object` when it names a rest prop the client reads.
    fn rest_prop(&self, object: &Expression<'_>) -> Option<(ReferenceId, SymbolId)> {
        if self.target != Target::Client {
            return None;
        }
        let Expression::Identifier(rest) = object.get_inner_expression() else {
            return None;
        };
        let symbol = self.res.symbol(rest)?;
        if self.res.binding(symbol).kind != BindingKind::RestProperty {
            return None;
        }
        Some((rest.reference_id.get()?, symbol))
    }

    /// `f` on `it`, with the members `it` holds directly as an assignment or an update held:
    /// upstream visits those with `it` as their parent, wherever the transform builds them.
    pub(super) fn holding<R>(
        &mut self,
        it: &mut Expression<'o>,
        f: impl FnOnce(&mut Self, &mut Expression<'o>) -> R,
    ) -> R {
        // Upstream erases types before it reads a write, so the write's target is bare.
        let mut strip = Strip::new(self.b.allocator());
        match it {
            Expression::AssignmentExpression(a) => strip.visit_assignment_target(&mut a.left),
            Expression::UpdateExpression(u) => {
                strip.visit_simple_assignment_target(&mut u.argument);
            }
            _ => {}
        }
        let depth = self.held.len();
        for member in held_members(it).into_iter().flatten() {
            if let Some((rest, _)) = self.rest_prop(member.object()) {
                self.held.push(rest);
            }
        }
        let result = f(self, it);
        self.held.truncate(depth);
        result
    }
}

/// The members a write holds directly as its target or its value, which upstream sees as a
/// member whose parent is the assignment or the update.
fn held_members<'e, 'o>(it: &'e Expression<'o>) -> [Option<&'e MemberExpression<'o>>; 2] {
    let target = SimpleAssignmentTarget::as_member_expression;
    match it {
        Expression::AssignmentExpression(assignment) => [
            assignment
                .left
                .as_simple_assignment_target()
                .and_then(target),
            assignment
                .right
                .get_inner_expression()
                .as_member_expression(),
        ],
        Expression::UpdateExpression(update) => [target(&update.argument), None],
        _ => [None, None],
    }
}
