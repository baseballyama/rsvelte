//! Whether a name a namespace exports and then declares again is one TypeScript's emit reads from
//! the namespace, so acorn sees no second declaration.

use oxc_ast::ast::{BindingIdentifier, Declaration, Statement, TSModuleBlock};
use oxc_span::Span;

/// Where `block` exports a value whose name is at `first`, whether it declares that name again
/// only with variables or classes, the shapes whose emit reads the namespace's property as
/// TypeScript does. Anything else, a function, an enum, a namespace or an alias, binds the name
/// anew.
pub(super) fn rewritten(block: &TSModuleBlock<'_>, first: Span) -> Option<bool> {
    let name = (block.body.iter()).find_map(|statement| exported_name(statement, first))?;
    Some((block.body.iter()).all(|statement| redeclares_as_variable(statement, name, first)))
}

/// The name of the variable, function or class `statement` exports at `first`.
fn exported_name<'s>(statement: &'s Statement<'_>, first: Span) -> Option<&'s str> {
    let Statement::ExportDeclaration(export) = statement else {
        return None;
    };
    match &export.declaration {
        Declaration::VariableDeclaration(variables) => (variables.declarations.iter())
            .flat_map(|declarator| declarator.id.get_binding_identifiers())
            .find(|id| id.span == first)
            .map(|id| id.name.as_str()),
        Declaration::FunctionDeclaration(function) => function
            .id
            .as_ref()
            .filter(|id| id.span == first)
            .map(|id| id.name.as_str()),
        Declaration::ClassDeclaration(class) => class
            .id
            .as_ref()
            .filter(|id| id.span == first)
            .map(|id| id.name.as_str()),
        _ => None,
    }
}

/// Whether `statement` leaves `name` alone, declares it at `first`, or declares it again with a
/// variable or a class that runs.
fn redeclares_as_variable(statement: &Statement<'_>, name: &str, first: Span) -> bool {
    let declaration = match statement {
        Statement::ExportDeclaration(export) => &export.declaration,
        statement => match statement.as_declaration() {
            Some(declaration) => declaration,
            None => return true,
        },
    };
    let names = |id: Option<&BindingIdentifier<'_>>| {
        id.is_some_and(|id| id.name == name && id.span != first)
    };
    match declaration {
        Declaration::VariableDeclaration(variables) => {
            !variables.declare
                || !(variables.declarations.iter())
                    .flat_map(|declarator| declarator.id.get_binding_identifiers())
                    .any(|id| names(Some(id)))
        }
        Declaration::ClassDeclaration(class) => !class.declare || !names(class.id.as_ref()),
        Declaration::FunctionDeclaration(function) => !names(function.id.as_ref()),
        Declaration::TSEnumDeclaration(it) => !names(Some(&it.id)),
        Declaration::TSNamespaceDeclaration(it) => !names(Some(&it.id)),
        Declaration::TSImportEqualsDeclaration(it) => !names(Some(&it.id)),
        _ => true,
    }
}
