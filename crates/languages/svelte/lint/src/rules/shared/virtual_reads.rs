//! The reads `svelte-eslint-parser` adds to names that no expression reads.

use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, Expression, Ident, ModuleExportName, Statement,
};
use oxc_semantic::SymbolId;
use rustc_hash::FxHashSet;

use super::nodes;
use crate::rule::File;

/// Top-level names with a virtual read, found by name as upstream finds them:
/// `let { a = $bindable() } = $props()` in runes mode, and `export { a } from '…'`, as a legacy
/// prop, although the re-export does not refer to `a`.
pub(crate) fn virtually_read(file: &File<'_>, runes: bool, out: &mut FxHashSet<SymbolId>) {
    let (Some(component), Some(resolution)) = (file.component(), file.resolution()) else {
        return;
    };
    let scoping = resolution.scoping();
    let scopes = [resolution.instance_scope(), scoping.root_scope_id()];
    let mut read = |name: Ident<'_>| {
        out.extend(
            scopes
                .iter()
                .find_map(|&scope| scoping.get_binding(scope, name)),
        );
    };
    let tree = file.javascript();
    for script in component.scripts() {
        for statement in &tree.get_program(script.program).body {
            match statement {
                Statement::VariableDeclaration(declaration) if runes => {
                    for declarator in &declaration.declarations {
                        if declarator.init.as_ref().is_some_and(nodes::is_props_call)
                            && matches!(declarator.id, BindingPattern::ObjectPattern(_))
                        {
                            bindable_names(&declarator.id, &mut |identifier| {
                                read(identifier.name);
                            });
                        }
                    }
                }
                Statement::ExportFromDeclaration(export) => {
                    for specifier in &export.specifiers {
                        if let ModuleExportName::IdentifierName(local) = &specifier.local {
                            read(local.name);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Every `name = $bindable(…)` in `pattern`, at any depth.
fn bindable_names<'a>(pattern: &BindingPattern<'a>, out: &mut impl FnMut(&BindingIdentifier<'a>)) {
    match pattern {
        BindingPattern::BindingIdentifier(_) => {}
        BindingPattern::ObjectPattern(object) => {
            for property in &object.properties {
                bindable_names(&property.value, out);
            }
            if let Some(rest) = &object.rest {
                bindable_names(&rest.argument, out);
            }
        }
        BindingPattern::ArrayPattern(array) => {
            for element in array
                .elements
                .iter()
                .filter_map(oxc_ast::ast::ArrayPatternElement::as_binding_pattern)
            {
                bindable_names(element, out);
            }
            if let Some(rest) = &array.rest {
                bindable_names(&rest.argument, out);
            }
        }
        BindingPattern::AssignmentPattern(assignment) => {
            if let BindingPattern::BindingIdentifier(identifier) = &assignment.left
                && let Expression::CallExpression(call) = &assignment.right
                && nodes::is_named(&call.callee, "$bindable")
            {
                out(identifier);
            }
            bindable_names(&assignment.left, out);
        }
    }
}
