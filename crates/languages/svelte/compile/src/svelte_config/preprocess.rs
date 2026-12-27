//! Whether a configuration's `preprocess` transpiles TypeScript.

use oxc_ast::AstKind;
use oxc_ast::ast::{CallExpression, Expression, ObjectExpression, Program};

use super::{Evaluated, Evaluator, Static};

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
        self.calls(preprocess, &mut calls, 0);
        calls.iter().any(|call| {
            let Expression::Identifier(callee) = &call.callee else {
                return false;
            };
            let from = |module, export| self.imports(program, callee, module, export);
            let option = |key| {
                let value = self.property(self.options(call)?, key, 0)?;
                self.to_static(&value, 0)
            };
            if from("@sveltejs/vite-plugin-svelte", "vitePreprocess") {
                return matches!(option("script"), Some(Static::Boolean(true)));
            }
            (from("svelte-preprocess", "sveltePreprocess") || from("svelte-preprocess", "default"))
                && !matches!(option("typescript"), Some(Static::Boolean(false)))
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
    pub(super) fn initializer(&self, node: &'a Expression<'a>) -> &'a Expression<'a> {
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
