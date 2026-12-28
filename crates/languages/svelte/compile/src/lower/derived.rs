//! `$.derived`'s callback for a value the template memoizes: a component's props and a render tag's
//! arguments.

use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::resolve::Resolution;

use super::Builder;
use super::builder::Runtime;

/// Upstream's `b.thunk(value)`, except that `() => f()` stays an arrow where the component
/// reassigns the function that `source`, the expression `value` was built from, calls.
pub(super) fn callback<'o>(
    b: &Builder<'o>,
    res: &Resolution,
    source: Option<&Expression<'_>>,
    value: Expression<'o>,
) -> Expression<'o> {
    let reassigned = match source {
        Some(Expression::CallExpression(call)) => match &call.callee {
            Expression::Identifier(callee) => {
                (res.symbol(callee)).is_some_and(|symbol| res.reassigned(symbol))
            }
            _ => false,
        },
        _ => false,
    };
    if reassigned {
        b.arrow(b.parameters([]), value)
    } else {
        b.thunk(value)
    }
}
