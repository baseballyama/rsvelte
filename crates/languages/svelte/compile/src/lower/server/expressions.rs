use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{Expression, FormalParameter};
use oxc_ast_visit::VisitMut;
use rsvelte_svelte_semantic::evaluate::{Evaluation, Evaluator};
use rsvelte_typescript_tree::{ExpressionIdentifier, ParametersIdentifier};

use super::ServerCompilationContext;
use crate::input::Target;
use crate::lower::script::ScriptRewrite;
use crate::lower::validation::Unit;

impl<'o> ServerCompilationContext<'_, 'o> {
    pub(super) fn rewrite(&self) -> ScriptRewrite<'_, 'o> {
        ScriptRewrite {
            dev: self.development.dev,
            experimental_async: self.waits.suspends(),
            tracker: Some(self.tracker),
            ..ScriptRewrite::new(self.b, Target::Server, self.res, Unit::Component)
        }
    }

    /// A template expression, lowered into the output.
    pub(super) fn expression(&self, e: ExpressionIdentifier) -> Expression<'o> {
        self.rewrite()
            .expression(self.javascript.get_expression(e).get_inner_expression())
    }

    /// Upstream's `scope.evaluate` of a template expression.
    pub(super) fn evaluate(&self, e: ExpressionIdentifier) -> Evaluation {
        Evaluator::new(self.res).evaluate(self.javascript.get_expression(e))
    }

    /// A snippet's parameters, lowered into the output.
    pub(super) fn parameters(
        &self,
        parameters: ParametersIdentifier,
    ) -> impl Iterator<Item = FormalParameter<'o>> + '_ {
        let parameters = self.javascript.get_parameters(parameters);
        debug_assert!(
            parameters.rest.is_none(),
            "validation refuses a rest parameter"
        );
        parameters.items.iter().map(move |p| {
            let mut p = p.clone_in_with_semantic_ids(self.b.allocator());
            self.rewrite().visit_formal_parameter(&mut p);
            p
        })
    }
}
