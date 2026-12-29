//! The `await`s upstream raises `experimental_async` at.

use oxc_ast::AstKind;
use oxc_ast_visit::Visit;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::Component;
use rsvelte_typescript_tree::{
    DeclarationIdentifier, ExpressionIdentifier, ParametersIdentifier, PatternIdentifier, Tree,
    document_span,
};

use crate::compiler_syntax_tree::CompilerSyntaxTree;
use crate::resolve::{Resolution, Roots, TemplateName, TemplateScope, derives_expression};

/// The `await`s and `for await`s that suspend rendering, as upstream raises `experimental_async` at
/// them: at the top level of the instance script or of a template expression, or in a `$derived(…)`
/// argument in any script, with no function between.
pub(super) fn suspending_awaits(
    component: &Component,
    compiler_syntax_tree: &CompilerSyntaxTree,
    resolution: &Resolution,
) -> Vec<Span> {
    struct Awaits<'t> {
        tree: &'t Tree,
        resolution: &'t Resolution,
        /// Whether the walk's top level suspends: the instance's and the template's, not the
        /// module's.
        top: bool,
        functions: u32,
        /// The function count at each `$derived(…)` the walk is in.
        deriveds: Vec<u32>,
        out: Vec<Span>,
    }
    impl Awaits<'_> {
        /// Keeps the `await` or `for await` at `span` if it suspends.
        fn suspend(&mut self, span: oxc_span::Span) {
            if (self.top && self.functions == 0) || self.deriveds.last() == Some(&self.functions) {
                self.out.push(document_span(span));
            }
        }
    }
    impl<'a> Visit<'a> for Awaits<'_> {
        fn enter_node(&mut self, kind: AstKind<'a>) {
            match kind {
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_) => self.functions += 1,
                AstKind::CallExpression(call)
                    if (self.resolution.rune_of_call(call)).is_some_and(derives_expression) =>
                {
                    self.deriveds.push(self.functions);
                }
                AstKind::AwaitExpression(e) => self.suspend(e.span),
                AstKind::ForOfStatement(it) if it.r#await => self.suspend(it.span),
                _ => {}
            }
        }

        fn leave_node(&mut self, kind: AstKind<'a>) {
            match kind {
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_) => self.functions -= 1,
                AstKind::CallExpression(call)
                    if (self.resolution.rune_of_call(call)).is_some_and(derives_expression) =>
                {
                    self.deriveds.pop();
                }
                _ => {}
            }
        }
    }
    impl Roots for Awaits<'_> {
        fn expression(&mut self, expression: ExpressionIdentifier) {
            self.visit_expression(self.tree.get_expression(expression));
        }

        fn bound(&mut self, expression: ExpressionIdentifier) {
            self.expression(expression);
        }

        fn declaration(&mut self, declaration: DeclarationIdentifier) {
            self.visit_variable_declaration(self.tree.get_declaration(declaration));
        }

        fn pattern(&mut self, pattern: PatternIdentifier) {
            self.visit_formal_parameter(self.tree.get_pattern(pattern));
        }

        fn parameters(&mut self, parameters: ParametersIdentifier) {
            self.visit_formal_parameters(self.tree.get_parameters(parameters));
        }

        fn name(&mut self, _: TemplateName) {}

        fn enter(&mut self, _: TemplateScope) {}

        fn leave(&mut self) {}
    }
    // Nearly every component has no `await`.
    if !resolution.awaits() {
        return Vec::new();
    }
    let tree = &component.javascript;
    let mut awaits = Awaits {
        tree,
        resolution,
        top: false,
        functions: 0,
        deriveds: Vec::new(),
        out: Vec::new(),
    };
    if let Some(module) = &component.module {
        awaits.visit_program(tree.get_program(module.program));
    }
    awaits.top = true;
    if let Some(instance) = &component.instance {
        awaits.visit_program(tree.get_program(instance.program));
    }
    crate::resolve::walk(compiler_syntax_tree, compiler_syntax_tree.root, &mut awaits);
    awaits.out
}

#[cfg(test)]
mod tests;
