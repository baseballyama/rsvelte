//! The names a module exports.

use oxc_ast::ast::{Declaration, ModuleExportName, Program, Statement};

/// Each name `program` exports, but the default and what `export *` takes from another module.
#[must_use]
pub fn exports(program: &Program<'_>) -> Vec<String> {
    let mut names = Vec::new();
    for statement in &program.body {
        match statement {
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::VariableDeclaration(variables) => {
                    for variable in &variables.declarations {
                        let bound = variable.id.get_binding_identifiers();
                        names.extend(bound.iter().map(|name| name.name.to_string()));
                    }
                }
                declaration => {
                    names.extend(declaration.id().map(|name| name.name.to_string()));
                }
            },
            Statement::ExportNamedDeclaration(export) => {
                names.extend((export.specifiers.iter()).filter_map(|it| name(&it.exported)));
            }
            Statement::ExportFromDeclaration(export) => {
                names.extend((export.specifiers.iter()).filter_map(|it| name(&it.exported)));
            }
            Statement::ExportAllDeclaration(export) => {
                names.extend(export.exported.as_ref().and_then(name));
            }
            _ => {}
        }
    }
    names.retain(|name| name != "default");
    names
}

/// `None` for a string with a lone surrogate.
fn name(name: &ModuleExportName<'_>) -> Option<String> {
    match name {
        ModuleExportName::StringLiteral(name) => name.value.as_str().map(str::to_owned),
        name => Some(name.name().as_str().to_owned()),
    }
}

#[cfg(test)]
mod tests;
