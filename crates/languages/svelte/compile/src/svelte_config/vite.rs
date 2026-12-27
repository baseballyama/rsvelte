//! The Svelte options a `vite.config.*` passes the `SvelteKit` or Svelte plugin, which svelte-check
//! takes from Vite, read without running the file.

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrayExpressionElement, CallExpression, Expression, IdentifierReference, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, ObjectExpression, Program, Statement,
};
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_span::SourceType;

use super::{Evaluated, Evaluator, MAX_DEPTH, Options, SvelteConfig, read};

/// The plugins whose options svelte-check takes from a `vite.config.*`, in the order it looks for
/// them: the module that exports each, and the export.
const VITE_PLUGINS: [(&str, &str); 2] = [
    ("@sveltejs/kit/vite", "sveltekit"),
    ("@sveltejs/vite-plugin-svelte", "svelte"),
];

/// The options a `vite.config.*` passes the `SvelteKit` or Svelte plugin as an object literal.
///
/// `path` names the file and `source` is its text. The options win over those of
/// `svelte_config`, the `svelte.config.*` beside it, which the plugin reads too. `None` when no
/// plugin call has such an argument, or the file does not parse, where svelte-check falls back to
/// the `svelte.config.*`.
#[must_use]
pub fn parse_vite(
    path: &std::path::Path,
    source: &str,
    svelte_config: Option<(&std::path::Path, &str)>,
) -> Option<SvelteConfig> {
    let source_type = SourceType::from_path(path).unwrap_or_else(|_| SourceType::mjs());
    let inline = read(source, source_type, Options::VitePlugin).ok()??;
    let base = svelte_config
        .and_then(|(path, source)| {
            read(source, super::source_type(path), Options::DefaultExport).ok()
        })
        .flatten()
        .unwrap_or_default();
    Some(inline.over(base).config())
}

/// Whether the `vite.config.*` at `path` may have a plugin that configures Svelte: it imports one,
/// or a file of the project or a module at run time, which can hold one.
pub(super) fn may_have_plugin(path: &std::path::Path, source: &str) -> bool {
    let source_type = SourceType::from_path(path).unwrap_or_else(|_| SourceType::mjs());
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    let mut imports = PluginImports(false);
    imports.visit_program(&program);
    imports.0
}

struct PluginImports(bool);

impl<'a> Visit<'a> for PluginImports {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        self.0 |= ['.', '/', '#']
            .iter()
            .any(|&start| it.source.value.starts_with(start))
            || (VITE_PLUGINS.iter()).any(|(module, _)| it.source.value == *module);
    }

    fn visit_import_expression(&mut self, _: &ImportExpression<'a>) {
        self.0 = true;
    }
}

impl<'a> Evaluator<'a> {
    /// The object literal a `vite.config.*` passes the first plugin of [`VITE_PLUGINS`] it calls
    /// in `plugins`, in its default export or the object `defineConfig` takes.
    pub(super) fn vite_plugin_options(
        &self,
        program: &'a Program<'a>,
    ) -> Option<&'a ObjectExpression<'a>> {
        let mut exported = Self::exported(program)?;
        if let Expression::CallExpression(call) = exported.without_parentheses()
            && let Expression::Identifier(callee) = &call.callee
            && callee.name == "defineConfig"
        {
            exported = call.arguments.first()?.as_expression()?;
        }
        let Evaluated::Object(config) = self.expression(exported, 0)? else {
            return None;
        };
        let plugins = self.function(config, "plugins")?;
        let mut calls = Vec::new();
        self.calls(plugins, &mut calls, 0);
        VITE_PLUGINS.iter().find_map(|&(module, export)| {
            calls.iter().find_map(|call| {
                let Expression::Identifier(callee) = &call.callee else {
                    return None;
                };
                if !self.imports(program, callee, module, export) {
                    return None;
                }
                match self.expression(call.arguments.first()?.as_expression()?, 0)? {
                    Evaluated::Object(options) => Some(options),
                    Evaluated::Static(_) => None,
                }
            })
        })
    }

    /// The calls in a `plugins` array, which Vite flattens, nested arrays and spreads included.
    pub(super) fn calls(
        &self,
        node: &'a Expression<'a>,
        out: &mut Vec<&'a CallExpression<'a>>,
        depth: usize,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        match self
            .initializer(node.without_parentheses())
            .without_parentheses()
        {
            Expression::CallExpression(call) => out.push(call),
            Expression::ArrayExpression(array) => {
                for element in &array.elements {
                    match element {
                        ArrayExpressionElement::SpreadElement(spread) => {
                            self.calls(&spread.argument, out, depth + 1);
                        }
                        element => {
                            if let Some(element) = element.as_expression() {
                                self.calls(element, out, depth + 1);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether `name` is the binding of `import { export } from 'module'` in `program`, or of
    /// `import name from 'module'` for the export `default`.
    pub(super) fn imports(
        &self,
        program: &'a Program<'a>,
        name: &IdentifierReference<'a>,
        module: &str,
        export: &str,
    ) -> bool {
        let scoping = self.semantic.scoping();
        let Some(symbol) = name
            .reference_id
            .get()
            .and_then(|reference| scoping.get_reference(reference).symbol_id())
        else {
            return false;
        };
        program.body.iter().any(|statement| {
            let Statement::ImportDeclaration(import) = statement else {
                return false;
            };
            import.source.value == module
                && import.specifiers.iter().flatten().any(|specifier| {
                    let imported = match specifier {
                        ImportDeclarationSpecifier::ImportSpecifier(specifier) => {
                            specifier.imported.name() == export
                        }
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => {
                            export == "default"
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => false,
                    };
                    imported && specifier.local().symbol_id.get() == Some(symbol)
                })
        })
    }
}
