//! What the template hands the script walk: each expression, declaration and pattern it reads.

use oxc_ast::ast::Expression;
use oxc_ast_visit::Visit;
use oxc_semantic::SymbolId;
use rsvelte_typescript_tree::{
    DeclarationIdentifier, ExpressionIdentifier, ParametersIdentifier, PatternIdentifier,
};

use super::{TOP, Walk};
use crate::compiler_syntax_tree::Each;
use crate::resolve::{Roots, TemplateName, TemplateScope};
use crate::warnings::Scripts;

impl Roots for Walk<'_> {
    fn expression(&mut self, expression: ExpressionIdentifier) {
        self.place = TOP;
        self.visit_expression(self.scripts.javascript.get_expression(expression));
    }

    fn bound(&mut self, expression: ExpressionIdentifier) {
        self.expression(expression);
    }

    fn declaration(&mut self, declaration: DeclarationIdentifier) {
        let declaration = self.scripts.javascript.get_declaration(declaration);
        // The scope of the bindings a template's `{let …}` or `{@const}` tag declares.
        self.declaration_scope = declaration
            .declarations
            .iter()
            .flat_map(|d| d.id.get_binding_identifiers())
            .find_map(|identifier| identifier.symbol_id.get())
            .map(|symbol| self.resolution.scoping().symbol_scope_id(symbol));
        self.place = TOP;
        self.visit_variable_declaration(declaration);
        self.declaration_scope = None;
    }

    fn declaration_tag(&mut self, declaration: DeclarationIdentifier) {
        self.declaration_tag = true;
        self.declaration(declaration);
        self.declaration_tag = false;
    }

    fn pattern(&mut self, pattern: PatternIdentifier) {
        self.place = TOP;
        self.visit_formal_parameter(self.scripts.javascript.get_pattern(pattern));
    }

    fn parameters(&mut self, parameters: ParametersIdentifier) {
        self.place = TOP;
        self.visit_formal_parameters(self.scripts.javascript.get_parameters(parameters));
    }

    fn name(&mut self, _: TemplateName) {}

    fn enter(&mut self, _: TemplateScope) {}

    fn leave(&mut self) {}
}

/// The item an `{#each}` block declares when the block's key is that same name.
pub(super) fn identity_keyed(each: &Each, scripts: &Scripts<'_>) -> Option<SymbolId> {
    let javascript = scripts.javascript;
    let context = javascript.get_pattern(each.context?);
    let oxc_ast::ast::BindingPattern::BindingIdentifier(item) = &context.pattern else {
        return None;
    };
    let Expression::Identifier(key) = javascript.get_expression(each.key?) else {
        return None;
    };
    (key.name == item.name)
        .then(|| item.symbol_id.get())
        .flatten()
}
