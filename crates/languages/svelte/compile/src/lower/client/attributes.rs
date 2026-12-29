mod class;
mod style;
mod with_spread;
mod without_spread;

use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::compiler_syntax_tree::{Attribute, AttributeValue};
use rsvelte_typescript_tree::ExpressionIdentifier;

use super::{ClientCompilationContext, Memo};
use crate::lower::script::Exempt;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Whether `expression` is evaluated again once it is: it reads state, or is not ready yet.
    pub(super) fn may_change(&self, expression: ExpressionIdentifier) -> bool {
        self.an.meta(expression).has_state || self.suspension(expression).is_async()
    }

    /// Upstream `build_attribute_value` (client).
    pub(super) fn attribute_value(
        &self,
        a: &Attribute,
        memo: &mut Memo<'o>,
        if_state: bool,
    ) -> (Expression<'o>, bool) {
        self.value_of(a, memo, if_state, Exempt::NONE)
    }

    /// [`Self::attribute_value`]; a component's value is a `callback` upstream visits as the
    /// component's own child.
    pub(super) fn value_of(
        &self,
        a: &Attribute,
        memo: &mut Memo<'o>,
        if_state: bool,
        exempt: Exempt,
    ) -> (Expression<'o>, bool) {
        match &a.value {
            AttributeValue::Boolean => (self.b.boolean(true), false),
            AttributeValue::Static(v) => (self.b.string(v), false),
            &(AttributeValue::Expression { expression, .. }
            | AttributeValue::Shorthand(expression)) => {
                let e = self.javascript.get_expression(expression);
                let built = self.callback(e.get_inner_expression(), exempt);
                let has_state = self.may_change(expression);
                (self.memoize(memo, expression, built, if_state), has_state)
            }
            AttributeValue::Interpolated(parts) => {
                let items = self.chunk_items(parts);
                self.template_chunk(&items, memo, if_state)
            }
            _ => {
                unreachable!("directives are lowered by `element`")
            }
        }
    }
}
