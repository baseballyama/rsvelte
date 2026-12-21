//! The instance script's directives, made the prologue of the component's function.

use oxc_ast::ast::{Argument, ArrowFunctionBody, Directive, Expression, FunctionBody, Statement};

use crate::lower::builder::Builder;

/// Makes the instance script's directives that open the component's function, or the server's
/// context callback in it, its prologue: upstream prints a directive bare, where it is one there.
/// Any other string statement is none, wherever it lands.
pub(in crate::lower) fn with_prologue<'o>(
    b: &Builder<'o>,
    mut function: Statement<'o>,
    component: rsvelte_svelte_semantic::input::ComponentInput<'_>,
) -> Statement<'o> {
    let directives = component.instance.map_or(&[][..], |instance| {
        component
            .javascript
            .get_program(instance)
            .directives
            .as_slice()
    });
    if let Statement::FunctionDeclaration(f) = &mut function
        && let Some(body) = &mut f.body
        && !directives.is_empty()
    {
        hoist_body(b, body, directives);
    }
    function
}

fn hoist_body<'o>(b: &Builder<'o>, body: &mut FunctionBody<'o>, directives: &[Directive<'_>]) {
    hoist_into(b, body, directives);
    if let [Statement::ExpressionStatement(statement)] = body.statements.as_mut_slice()
        && let Expression::CallExpression(call) = &mut statement.expression
        && let Some(Argument::ArrowFunctionExpression(callback)) = call.arguments.first_mut()
        && let ArrowFunctionBody::FunctionBody(body) = &mut callback.body
    {
        hoist_into(b, body, directives);
    }
}

fn hoist_into<'o>(b: &Builder<'o>, body: &mut FunctionBody<'o>, directives: &[Directive<'_>]) {
    let hoisted: Vec<_> = (body.statements.iter())
        .map_while(|s| match s {
            Statement::ExpressionStatement(e) => match &e.expression {
                Expression::StringLiteral(literal) => directives
                    .iter()
                    .find(|d| d.expression.span == literal.span),
                _ => None,
            },
            _ => None,
        })
        .collect();
    body.statements.drain(..hoisted.len());
    for directive in hoisted {
        // Printed as written: a directive's escapes are part of what it means.
        let span = directive.expression.span;
        body.directives
            .push(b.directive(span, directive.directive.as_str()));
    }
}
