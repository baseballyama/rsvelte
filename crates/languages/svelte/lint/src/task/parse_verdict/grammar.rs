use oxc_ast::ast::{
    ArrowFunctionExpression, Class, Expression, FormalParameters, Function, ImportDeclaration,
    ImportPhase, MethodDefinition, MethodDefinitionKind, PrivateFieldExpression,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;
use rsvelte_svelte_syntax::syntax_tree::Component;
use rsvelte_typescript_tree::ProgramIdentifier;

/// The programs of `component`: `<script module>`, then `<script>`.
pub(super) fn module_first_programs(
    component: &Component,
) -> impl Iterator<Item = ProgramIdentifier> + Clone {
    let scripts = component.module.iter().chain(&component.instance);
    scripts.map(|script| script.program)
}

/// What tsc's scanner rejects first in the scripts that oxc and Svelte's parser read, as
/// typescript-eslint throws it: a legacy octal number or escape, and a source phase import.
pub(super) fn scanner_rejection(component: &Component) -> Option<(String, u32)> {
    let tree = &component.javascript;
    let mut scanner = Scanner { first: None };
    for program in module_first_programs(component) {
        let program = tree.get_program(program);
        if let Some((message, span)) = rsvelte_typescript_tree::first_legacy_octal(program) {
            scanner.reject(message, span.start);
        }
        scanner.visit_program(program);
    }
    scanner.first
}

struct Scanner {
    first: Option<(String, u32)>,
}

impl Scanner {
    fn reject(&mut self, message: String, at: u32) {
        if self.first.as_ref().is_none_or(|(_, first)| at < *first) {
            self.first = Some((message, at));
        }
    }
}

impl<'a> Visit<'a> for Scanner {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        // TypeScript reads `import source x` as an import of `source`, followed by `x`.
        if it.phase == Some(ImportPhase::Source)
            && let Some(local) = (it.specifiers.iter().flatten()).next()
        {
            let at = local.span().start;
            self.reject("'=' expected.".to_owned(), at);
        }
        walk::walk_import_declaration(self, it);
    }
}

/// Where tsc's parser rejects a private name in an optional chain, which acorn and oxc accept.
pub(super) fn optional_private_name(component: &Component) -> Option<u32> {
    let tree = &component.javascript;
    let mut found = OptionalPrivateName { first: None };
    for program in module_first_programs(component) {
        let program = tree.get_program(program);
        let text = program.span.source_text(program.source_text);
        if text.contains("?.") && text.contains('#') {
            found.visit_program(program);
        }
    }
    found.first
}

struct OptionalPrivateName {
    first: Option<u32>,
}

impl<'a> Visit<'a> for OptionalPrivateName {
    fn visit_private_field_expression(&mut self, it: &PrivateFieldExpression<'a>) {
        if (it.optional || optional_chain(&it.object)) && self.first.is_none() {
            self.first = Some(it.field.span.start);
        }
        walk::walk_private_field_expression(self, it);
    }
}

/// Whether `expression` is a link of an optional chain after its `?.`.
fn optional_chain(expression: &Expression<'_>) -> bool {
    match expression {
        Expression::StaticMemberExpression(it) => it.optional || optional_chain(&it.object),
        Expression::ComputedMemberExpression(it) => it.optional || optional_chain(&it.object),
        Expression::PrivateFieldExpression(it) => it.optional || optional_chain(&it.object),
        Expression::CallExpression(it) => it.optional || optional_chain(&it.callee),
        Expression::TSNonNullExpression(it) => optional_chain(&it.expression),
        _ => false,
    }
}

/// Where typescript-estree rejects a decorator on a parameter, which Svelte's parser and oxc
/// accept: it allows one only on a constructor, a method or a setter with a body, in a class
/// declaration.
pub(super) fn misplaced_parameter_decorator(component: &Component) -> Option<u32> {
    let tree = &component.javascript;
    let mut found = ParameterDecorator {
        declaration: false,
        allowed: None,
        first: None,
    };
    for program in module_first_programs(component) {
        let program = tree.get_program(program);
        if program.span.source_text(program.source_text).contains('@') {
            found.visit_program(program);
        }
    }
    found.first
}

struct ParameterDecorator {
    /// Whether the innermost class is a declaration.
    declaration: bool,
    /// The function of the method whose parameters may have decorators.
    allowed: Option<Span>,
    first: Option<u32>,
}

impl ParameterDecorator {
    fn check(&mut self, parameters: &FormalParameters<'_>, allowed: bool) {
        let decorator =
            (parameters.items.iter()).find_map(|parameter| parameter.decorators.first());
        if let (Some(decorator), false, None) = (decorator, allowed, self.first) {
            self.first = Some(decorator.span.start);
        }
    }
}

impl<'a> Visit<'a> for ParameterDecorator {
    fn visit_class(&mut self, it: &Class<'a>) {
        let outer = std::mem::replace(&mut self.declaration, it.is_declaration());
        walk::walk_class(self, it);
        self.declaration = outer;
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        let kind = matches!(
            it.kind,
            MethodDefinitionKind::Constructor
                | MethodDefinitionKind::Method
                | MethodDefinitionKind::Set
        );
        if self.declaration && kind && it.value.body.is_some() {
            self.allowed = Some(it.value.span);
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        let allowed = self.allowed == Some(it.span);
        self.check(&it.params, allowed);
        walk::walk_function(self, it, flags);
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        self.check(&it.params, false);
        walk::walk_arrow_function_expression(self, it);
    }
}
