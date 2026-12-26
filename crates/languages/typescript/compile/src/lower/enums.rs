//! An enum's members, as TypeScript's `transformEnumMember` writes them.

use oxc_allocator::ArenaVec;
use oxc_ast::ast::{Expression, Statement, TSEnumMember, UnaryOperator};
use oxc_ast_visit::VisitMut;
use oxc_span::SPAN;
use oxc_syntax::scope::ScopeId;

use super::Lowering;
use super::evaluate::Constant;

impl<'a> Lowering<'a, '_> {
    /// `E[E["A"] = 0] = "A";` for each member, or `E["A"] = "a";` for one whose value is a string.
    pub(super) fn enum_members(
        &mut self,
        members: ArenaVec<'a, TSEnumMember<'a>>,
        scope: ScopeId,
        parameter: &'a str,
    ) -> ArenaVec<'a, Statement<'a>> {
        let mut statements = ArenaVec::with_capacity_in(members.len(), &self.b);
        for member in members {
            let name = member.id.static_name();
            let evaluated = (name.as_str())
                .and_then(|name| self.scoping.get_binding(scope, name.into()))
                .and_then(|symbol| self.census.value(symbol))
                .cloned()
                .unwrap_or_default();
            let string = evaluated.is_string();
            let init = match (evaluated.value, member.initializer) {
                (Some(Constant::Number(n)), _) => self.number(n),
                (Some(Constant::String(s)), _) => self.b.string(&s),
                (None, Some(mut init)) => {
                    self.visit_expression(&mut init);
                    init
                }
                (None, None) => self.b.void0(),
            };
            let object = || self.b.id(parameter);
            let key = || Expression::new_string_literal(SPAN, name, None, &self.b);
            let assigned = self.b.computed(object(), key());
            let assignment = self.b.assign_member(assigned, init);
            let statement = if string {
                assignment
            } else {
                let reverse = self.b.computed(object(), assignment);
                self.b.assign_member(reverse, key())
            };
            // At the member's span, so its comments stay with it.
            statements.push(Statement::new_expression_statement(
                member.span,
                statement,
                &self.b,
            ));
        }
        statements
    }

    /// TypeScript's `createNumericLiteral` of `n`, the sign as a prefix.
    fn number(&self, n: f64) -> Expression<'a> {
        let magnitude = |n: f64| {
            if n.is_nan() {
                self.b.id("NaN")
            } else if n.is_infinite() {
                self.b.id("Infinity")
            } else {
                self.b.number(n)
            }
        };
        if n < 0.0 {
            self.b.unary(UnaryOperator::UnaryNegation, magnitude(-n))
        } else {
            // `-0` is not below zero, and TypeScript writes it as `0`.
            magnitude(n.abs())
        }
    }
}
