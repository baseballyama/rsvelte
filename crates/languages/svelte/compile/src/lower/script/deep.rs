//! `$state.deep(…)` as an expression of its own, outside a declaration or a class field.

use oxc_allocator::TakeIn;
use oxc_ast::ast::Expression;
use oxc_ast_visit::VisitMut;

use super::ScriptRewrite;
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::javascript::into_without_typescript;

impl<'o> ScriptRewrite<'_, 'o> {
    /// The value of a `$state.deep(…)` that declares no variable or field, and whether it is the
    /// argument itself, not a proxy of it.
    pub(super) fn deep_state(&mut self, it: &mut Expression<'o>) -> (Expression<'o>, bool) {
        let b = self.b;
        let Expression::CallExpression(call) = it.get_inner_expression_mut() else {
            unreachable!("a rune is a call")
        };
        let Some(argument) = call.arguments.take_in(b).into_iter().next() else {
            return (b.void0(), true);
        };
        let mut value = into_without_typescript(argument.into_expression());
        self.visit_expression(&mut value);
        if self.target == Target::Client && self.res.should_proxy(&value) {
            (b.runtime("proxy", [value]), false)
        } else {
            (value, true)
        }
    }

    /// Upstream `unwrap_call`: rewrites a `$state.deep(…)` that is called, tags a template or is
    /// deleted, where the argument left alone would be a reference; `false` when `it` is none.
    pub(super) fn deep_state_as_value(&mut self, it: &mut Expression<'o>) -> bool {
        if !matches!(self.res.rune(it), Some(("$state.deep", _))) {
            return false;
        }
        let (value, bare) = self.deep_state(it);
        *it = if bare {
            self.b.sequence([self.b.number(0.0), value])
        } else {
            value
        };
        true
    }
}
