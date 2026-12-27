//! An enum as the function TypeScript runs its members in, each written as `transformEnumMember`
//! writes it.

use oxc_allocator::{ArenaBox, ArenaVec, TakeIn};
use oxc_ast::ast::{
    Expression, FunctionBody, Statement, TSEnumDeclaration, TSEnumMember, UnaryOperator,
};
use oxc_ast_visit::VisitMut;
use oxc_span::{SPAN, Span};
use oxc_syntax::scope::ScopeId;
use rustc_hash::FxHashSet;

use super::evaluate::Constant;
use super::{Container, Export, Lowering, call_span};

impl<'a> Lowering<'a> {
    pub(super) fn lower_enum(
        &mut self,
        declaration: ArenaBox<'a, TSEnumDeclaration<'a>>,
        at: (Span, Export<'a>),
        declared: &mut FxHashSet<&'a str>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        let mut declaration = declaration.unbox();
        let name = self.b.str(&declaration.id.name);
        let scope = declaration.body.scope_id();
        // An enum has no locals for TypeScript to rename its parameter after.
        let parameter = name;
        let body_span = declaration.body.span;
        let has_var = self.declare_object(name, at, declared, out);
        self.containers.push(Container {
            parameter,
            scope,
            is_enum: true,
        });
        let members = declaration.body.members.take_in(&self.b);
        let statements = self.enum_members(members, scope, parameter);
        self.containers.pop();
        let body = FunctionBody::boxed(body_span, [], statements, &self.b);
        out.push(self.call_with_object(
            name,
            parameter,
            call_span(at, body_span, has_var),
            (body, scope),
        ));
    }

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
