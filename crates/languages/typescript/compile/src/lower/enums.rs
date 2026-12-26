//! An enum's members, as TypeScript's `transformEnumMember` writes them.

use oxc_allocator::ArenaVec;
use oxc_ast::ast::{BinaryOperator, Expression, Statement, TSEnumMember, UnaryOperator};
use oxc_ast_visit::VisitMut;
use oxc_span::SPAN;
use oxc_syntax::constant_value::ConstantValue;
use oxc_syntax::scope::ScopeId;

use super::Lowering;

impl<'a> Lowering<'a, '_> {
    /// `E[E["A"] = 0] = "A";` for each member, or `E["A"] = "a";` for one whose value is a string.
    pub(super) fn enum_members(
        &mut self,
        members: ArenaVec<'a, TSEnumMember<'a>>,
        scope: ScopeId,
        parameter: &'a str,
    ) -> ArenaVec<'a, Statement<'a>> {
        let mut statements = ArenaVec::with_capacity_in(members.len(), &self.b);
        // A member without a value follows a number by one; after anything else it is undefined.
        let mut previous = Some(-1.0);
        for member in members {
            let name = member.id.static_name();
            let value = (name.as_str())
                .and_then(|name| self.scoping.get_binding(scope, name.into()))
                .and_then(|symbol| self.scoping.get_enum_member_value(symbol))
                .cloned();
            let (init, string) = match (value, member.initializer) {
                (Some(ConstantValue::Number(n)), _) => {
                    previous = Some(n);
                    (self.number(n), false)
                }
                (Some(ConstantValue::String(s)), _) => {
                    previous = None;
                    (self.b.string(&s), true)
                }
                (None, Some(mut init)) => {
                    previous = None;
                    self.visit_expression(&mut init);
                    let string = is_syntactically_string(&init);
                    (init, string)
                }
                (None, None) => match previous {
                    Some(n) => {
                        previous = Some(n + 1.0);
                        (self.number(n + 1.0), false)
                    }
                    None => (self.b.void0(), false),
                },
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
            statements.push(super::statement_at(&self.b, member.span, statement));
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
            magnitude(n)
        }
    }
}

/// TypeScript's `isSyntacticallyString`, which looks through parentheses only.
fn is_syntactically_string(expression: &Expression<'_>) -> bool {
    match expression.without_parentheses() {
        Expression::StringLiteral(_) | Expression::TemplateLiteral(_) => true,
        Expression::BinaryExpression(binary) => {
            binary.operator == BinaryOperator::Addition
                && (is_syntactically_string(&binary.left) || is_syntactically_string(&binary.right))
        }
        _ => false,
    }
}
