//! Whether a configuration's `preprocess` transpiles TypeScript.

use oxc_ast::AstKind;
use oxc_ast::ast::{CallExpression, Expression, ObjectExpression, Program};

use super::{Evaluated, Evaluator};

impl<'a> Evaluator<'a> {
    /// Whether `preprocess`, one preprocessor or an array of them, has one known to transpile a
    /// `lang="ts"` script: `vitePreprocess({ script: true })`, or `svelte-preprocess` unless its
    /// `typescript` is `false`.
    pub(super) fn transpiles_typescript(
        &self,
        program: &'a Program<'a>,
        preprocess: &'a Expression<'a>,
    ) -> bool {
        let mut calls = Vec::new();
        Self::calls(self.initializer(preprocess), &mut calls, 0);
        calls.iter().any(|call| {
            let Expression::Identifier(callee) = &call.callee else {
                return false;
            };
            let from = |module, export| self.imports(program, callee, module, export);
            let option = |key| {
                self.options(call)
                    .and_then(|options| self.flag(options, key))
            };
            if from("@sveltejs/vite-plugin-svelte", "vitePreprocess") {
                return option("script") == Some(true);
            }
            (from("svelte-preprocess", "sveltePreprocess") || from("svelte-preprocess", "default"))
                && option("typescript") != Some(false)
        })
    }

    /// The object literal a call takes as its first argument.
    fn options(&self, call: &'a CallExpression<'a>) -> Option<&'a ObjectExpression<'a>> {
        match self.expression(call.arguments.first()?.as_expression()?, 0)? {
            Evaluated::Object(options) => Some(options),
            Evaluated::Static(_) => None,
        }
    }

    /// What declares the variable `node` names, else `node`.
    fn initializer(&self, node: &'a Expression<'a>) -> &'a Expression<'a> {
        let Expression::Identifier(identifier) = node else {
            return node;
        };
        let scoping = self.semantic.scoping();
        (identifier.reference_id.get())
            .and_then(|reference| scoping.get_reference(reference).symbol_id())
            .and_then(|symbol| {
                let declaration = scoping.symbol_declaration(symbol);
                match self.semantic.nodes().kind(declaration) {
                    AstKind::VariableDeclarator(variable)
                        if variable.id.is_binding_identifier() =>
                    {
                        variable.init.as_ref()
                    }
                    _ => None,
                }
            })
            .unwrap_or(node)
    }
}
