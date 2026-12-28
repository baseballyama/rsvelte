//! The names a namespace exports and declares again, where TypeScript's emit reads either the
//! namespace's property or a binding of the body, whichever its binder saw first.

use oxc_ast::ast::{
    BindingIdentifier, Class, Declaration, Expression, Function, Statement, TSGlobalDeclaration,
    TSModuleBlock, TSNamespaceDeclaration, VariableDeclarationKind,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;
use oxc_syntax::scope::ScopeFlags;

/// The first declaration that declares again a name a namespace's body exports, where
/// TypeScript's emit reads a binding of the body that the lowering reads from the namespace.
#[must_use]
pub fn first_namespace_redeclaration(program: &oxc_ast::ast::Program<'_>) -> Option<Span> {
    let mut find = Find(None);
    find.visit_program(program);
    find.0
}

/// What a declaration in a namespace's body binds, as TypeScript's binder tells duplicates apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binds {
    Var,
    Lexical,
    Function,
    Class,
    Enum,
    Namespace,
    Alias,
}

impl Binds {
    /// Whether TypeScript merges the two, so neither binds the name anew.
    const fn merges(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Namespace, _)
                | (_, Self::Namespace)
                | (Self::Var, Self::Var)
                | (Self::Enum, Self::Enum)
        )
    }
}

struct Find(Option<Span>);

impl<'a> Visit<'a> for Find {
    fn visit_ts_module_block(&mut self, it: &TSModuleBlock<'a>) {
        if self.0.is_none() {
            self.0 = redeclaration(it);
        }
        walk::walk_ts_module_block(self, it);
    }

    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        if !it.declare {
            walk::walk_ts_namespace_declaration(self, it);
        }
    }

    fn visit_ts_global_declaration(&mut self, it: &TSGlobalDeclaration<'a>) {
        if !it.declare {
            walk::walk_ts_global_declaration(self, it);
        }
    }

    // A namespace is declared only among statements, never inside code.
    fn visit_expression(&mut self, _: &Expression<'a>) {}

    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

    fn visit_class(&mut self, _: &Class<'a>) {}
}

/// The second declaration of a name `block` exports and declares again, if TypeScript's binder
/// keeps the two apart and the first is not the export the lowering reads.
fn redeclaration(block: &TSModuleBlock<'_>) -> Option<Span> {
    let mut declared: Vec<(&str, Span, Binds, bool)> = Vec::new();
    for statement in &block.body {
        let (declaration, exported) = match statement {
            Statement::ExportDeclaration(export) => (&export.declaration, true),
            statement => match statement.as_declaration() {
                Some(declaration) => (declaration, false),
                None => continue,
            },
        };
        bindings(declaration, &mut |id, binds| {
            declared.push((id.name.as_str(), id.span, binds, exported));
        });
    }
    // Stable, so each name's declarations stay in the order the binder sees them.
    declared.sort_by_key(|&(name, ..)| name);
    (declared.chunk_by(|a, b| a.0 == b.0))
        .filter(|list| {
            let exports_variable = list.iter().any(|&(_, _, binds, exported)| {
                exported
                    && matches!(
                        binds,
                        Binds::Var | Binds::Lexical | Binds::Function | Binds::Class
                    )
            });
            let apart = (1..list.len()).any(|index| {
                list[..index]
                    .iter()
                    .any(|earlier| !earlier.2.merges(list[index].2))
            });
            exports_variable && apart && rewritten(block, list[0].1) != Some(true)
        })
        .map(|list| list[1].1)
        .min_by_key(|span| span.start)
}

/// Calls `each` with every name `declaration` binds at runtime and what binds it.
fn bindings<'s>(
    declaration: &'s Declaration<'_>,
    each: &mut impl FnMut(&'s BindingIdentifier<'_>, Binds),
) {
    match declaration {
        Declaration::VariableDeclaration(variables) if !variables.declare => {
            let binds = if variables.kind == VariableDeclarationKind::Var {
                Binds::Var
            } else {
                Binds::Lexical
            };
            for declarator in &variables.declarations {
                for id in declarator.id.get_binding_identifiers() {
                    each(id, binds);
                }
            }
        }
        Declaration::FunctionDeclaration(function)
            if !function.declare && function.body.is_some() =>
        {
            function.id.iter().for_each(|id| each(id, Binds::Function));
        }
        Declaration::ClassDeclaration(class) if !class.declare => {
            class.id.iter().for_each(|id| each(id, Binds::Class));
        }
        Declaration::TSEnumDeclaration(it) if !it.declare => each(&it.id, Binds::Enum),
        Declaration::TSNamespaceDeclaration(it) if !it.declare => each(&it.id, Binds::Namespace),
        Declaration::TSImportEqualsDeclaration(it) if it.import_kind.is_value() => {
            each(&it.id, Binds::Alias);
        }
        _ => {}
    }
}

/// Where `block` exports a value whose name is at `first`, whether it declares that name again
/// only with variables or classes, the shapes whose emit reads the namespace's property as
/// TypeScript does. Anything else, a function, an enum, a namespace or an alias, binds the name
/// anew.
pub(crate) fn rewritten(block: &TSModuleBlock<'_>, first: Span) -> Option<bool> {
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

#[cfg(test)]
mod tests;
