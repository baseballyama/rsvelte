//! `$.derived`'s callback for a value the template memoizes: a component's props and a render tag's
//! arguments.

use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::resolve::Resolution;

/// Whether `source` is a call of a function the component reassigns: upstream's `b.thunk` then
/// keeps `() => f()` an arrow, so that the derived reads the function again.
pub(super) fn calls_reassigned(res: &Resolution, source: &Expression<'_>) -> bool {
    matches!(source, Expression::CallExpression(call)
        if matches!(&call.callee, Expression::Identifier(callee)
            if res.symbol(callee).is_some_and(|symbol| res.reassigned(symbol))))
}
