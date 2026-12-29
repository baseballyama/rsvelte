use oxc_ast::ast::LogicalOperator;
use oxc_span::Span;
use rsvelte_svelte_semantic::compiler_syntax_tree::Element;
use rsvelte_svelte_semantic::evaluate::Evaluator;

use super::{ClientCompilationContext, Lists, Memo};
use crate::lower::builder::Runtime;

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn title(&self, element: &Element, lists: &mut Lists<'o>) {
        let b = self.b;
        let mut memo = Memo::default();
        let items = &self.plan.fragment(element.children).items;
        let (mut value, has_state) = self.template_chunk(items, &mut memo, false);
        if !Evaluator::in_scope(self.res, self.scope)
            .evaluate(&value)
            .is_defined
        {
            value = b.logical(value, LogicalOperator::Coalesce, b.string(""));
        }
        // Upstream maps `title` to the element's name.
        let name = Span::new(element.name.start_offset, element.name.end_offset);
        let title = b.member_at(b.member(b.id("$"), "document"), "title", name);
        let mut update = b.assign_member(title, value);
        let effect = memo.into_effect_of(self, &mut update);
        let callback = b.arrow_block(effect.parameters, [b.statement(update)], false);
        let arguments = super::memo::effect_arguments(callback, effect.values);
        let method = if has_state {
            "deferred_template_effect"
        } else {
            "effect"
        };
        lists
            .after
            .push(b.statement(b.runtime_some(method, arguments)));
    }
}
