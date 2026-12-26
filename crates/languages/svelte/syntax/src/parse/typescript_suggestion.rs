//! Upstream's suggestion to add `lang="ts"` to a JavaScript component it rejects.

use oxc_ast::AstKind;
use oxc_ast_visit::Visit;
use rsvelte_typescript_tree::Tree;

use super::{Markup, ParseError, Recording, Scripts, parse_as, svelte_error};

/// `error`, the error of a JavaScript component the compiler parses, as upstream raises it: a
/// `js_parse_error` that suggests `lang="ts"` where the component, read as TypeScript, parses
/// and holds TypeScript.
///
/// What oxc's checker finds after the parser does not stop the TypeScript reading here, where it
/// stops upstream's.
#[cold]
pub(super) fn suggest_typescript(source_text: &str, mut error: ParseError) -> ParseError {
    let code = &*error.error.code;
    if code != "js_parse_error" && code != "expected_token" {
        return error;
    }
    let read = parse_as(
        source_text,
        Scripts::Read,
        Markup::Compiler,
        Recording::None,
        true,
    );
    let Ok(component) = read.0 else {
        return error;
    };
    let tree = &component.javascript;
    let parses = component.style_error().is_none()
        && tree.acorn_rejection().is_none()
        && tree.acorn_rejection_outside_programs().is_none();
    if !parses || !holds_typescript(tree) {
        return error;
    }
    let message = if code == "js_parse_error" {
        error.error.message.lines().next().unwrap_or_default()
    } else {
        "Unexpected token"
    };
    let message = format!("{message} (did you forget to add `lang=\"ts\"`?)");
    error.error = svelte_error("js_parse_error", message, error.error.span);
    error
}

/// Whether a part of `tree` holds a node of TypeScript's own syntax.
fn holds_typescript(tree: &Tree) -> bool {
    let mut finder = TypeScriptFinder(false);
    for (_, program) in tree.programs() {
        finder.visit_program(program);
    }
    for (_, expression) in tree.expressions() {
        finder.visit_expression(expression);
    }
    for (_, declaration) in tree.declarations() {
        finder.visit_variable_declaration(declaration);
    }
    for (_, pattern) in tree.patterns() {
        finder.visit_formal_parameter(pattern);
    }
    for (_, parameters) in tree.parameters() {
        finder.visit_formal_parameters(parameters);
    }
    finder.0
}

struct TypeScriptFinder(bool);

impl<'a> Visit<'a> for TypeScriptFinder {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        // oxc names each of its TypeScript node types `TS…`, except a parameter property, which
        // acorn-typescript reads as a `TSParameterProperty`; this runs only on a rejected
        // component.
        self.0 = self.0
            || matches!(kind, AstKind::FormalParameter(parameter) if parameter.has_modifier())
            || format!("{:?}", kind.ty()).starts_with("TS");
    }
}

#[cfg(test)]
mod tests;
