use oxc_ast::ast::Expression;
use rsvelte_typescript_tree::ExpressionIdentifier;

use super::ClientCompilationContext;
use crate::input::Target;
use crate::lower::script::{Exempt, ScriptRewrite};
use crate::lower::validation::Unit;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// The template expression `e`, rewritten for the client.
    pub(super) fn expression(&self, e: ExpressionIdentifier) -> Expression<'o> {
        self.rewrite(self.javascript.get_expression(e).get_inner_expression())
    }

    /// `e`, a callback upstream visits as its element's or component's own child, whose write
    /// a development build leaves unchecked.
    pub(super) fn callback(&self, e: &Expression<'_>, exempt: Exempt) -> Expression<'o> {
        self.rewriter().callbacks(e, exempt)
    }

    /// `e`, a node of the component's tree, rewritten for the client.
    pub(super) fn rewrite(&self, e: &Expression<'_>) -> Expression<'o> {
        self.rewriter().expression(e)
    }

    pub(super) fn rewriter(&self) -> ScriptRewrite<'_, 'o> {
        ScriptRewrite {
            accessors: self.custom_element.is_some(),
            template: Some(&self.reads),
            shadows: Some(&self.shadows),
            stores: self.stores,
            invalidates: Some(&self.invalidates),
            experimental_async: self.experimental_async,
            dev: self.development.dev,
            tracker: Some(self.tracker),
            ..ScriptRewrite::new(self.b, Target::Client, self.res, Unit::Component)
        }
    }
}
