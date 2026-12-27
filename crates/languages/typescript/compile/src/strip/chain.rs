//! The chain of members and calls a tag holds, and the types the strip erases from it.

use oxc_ast::ast::{
    Expression, TSAsExpression, TSInstantiationExpression, TSNonNullExpression,
    TSSatisfiesExpression, TSTypeAnnotation, TSTypeAssertion, TSTypeParameterDeclaration,
    TSTypeParameterInstantiation,
};
use oxc_ast_visit::Visit;

/// The object or callee each link of a chain of members and calls reads, if `e` is a link.
fn link_object<'e, 'a>(e: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
    Some(match e {
        Expression::StaticMemberExpression(it) => &it.object,
        Expression::ComputedMemberExpression(it) => &it.object,
        Expression::PrivateFieldExpression(it) => &it.object,
        Expression::CallExpression(it) => &it.callee,
        Expression::TSNonNullExpression(it) => &it.expression,
        Expression::TSInstantiationExpression(it) => &it.expression,
        _ => return None,
    })
}

/// Whether `e` holds TypeScript syntax the strip erases, anywhere inside it.
pub(super) fn holds_types(e: &Expression<'_>) -> bool {
    let mut find = FindTypes(false);
    find.visit_expression(e);
    find.0
}

struct FindTypes(bool);

impl<'a> Visit<'a> for FindTypes {
    fn visit_ts_non_null_expression(&mut self, _: &TSNonNullExpression<'a>) {
        self.0 = true;
    }

    fn visit_ts_as_expression(&mut self, _: &TSAsExpression<'a>) {
        self.0 = true;
    }

    fn visit_ts_satisfies_expression(&mut self, _: &TSSatisfiesExpression<'a>) {
        self.0 = true;
    }

    fn visit_ts_type_assertion(&mut self, _: &TSTypeAssertion<'a>) {
        self.0 = true;
    }

    fn visit_ts_instantiation_expression(&mut self, _: &TSInstantiationExpression<'a>) {
        self.0 = true;
    }

    fn visit_ts_type_parameter_instantiation(&mut self, _: &TSTypeParameterInstantiation<'a>) {
        self.0 = true;
    }

    fn visit_ts_type_parameter_declaration(&mut self, _: &TSTypeParameterDeclaration<'a>) {
        self.0 = true;
    }

    fn visit_ts_type_annotation(&mut self, _: &TSTypeAnnotation<'a>) {
        self.0 = true;
    }
}

/// Whether a chain of members and calls, outside any chain expression, has a `?.` link.
pub(super) fn links_optionally(mut e: &Expression<'_>) -> bool {
    loop {
        let optional = match e {
            Expression::StaticMemberExpression(it) => it.optional,
            Expression::ComputedMemberExpression(it) => it.optional,
            Expression::PrivateFieldExpression(it) => it.optional,
            Expression::CallExpression(it) => it.optional,
            _ => false,
        };
        if optional {
            return true;
        }
        let Some(object) = link_object(e) else {
            return false;
        };
        e = object;
    }
}
