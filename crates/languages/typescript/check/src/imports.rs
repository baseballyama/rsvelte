//! The modules a script names, which the checker resolves.

use oxc_ast::ast::{
    CallExpression, ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportExpression, Program, Statement, StringLiteral, TSExternalModuleDeclaration,
    TSImportEqualsDeclaration, TSImportType, TSModuleReference,
};
use oxc_ast_visit::{Visit, walk};
use rsvelte_typescript_tree::node_span;

use crate::Import;

mod documented;
mod silenced;

/// Each module specifier `program` imports, re-exports from or loads with `import()`, in a type
/// too, or augments, by its string literal, with the names a static import binds.
///
/// The `JSDoc` of a JavaScript program names modules too.
/// `source` is the text `program` was read from.
#[must_use]
pub fn imports(program: &Program<'_>, source: &str) -> Vec<Import> {
    let mut found = Specifiers {
        found: Vec::new(),
        module: program.body.iter().any(Statement::is_module_declaration),
        javascript: program.source_type.is_javascript(),
    };
    found.visit_program(program);
    if program.source_type.is_javascript() {
        let documented = documented::imports(&program.comments, source);
        found.found.extend(documented);
    }
    for import in &mut found.found {
        import.silenced = silenced::by(&program.comments, source, import.at.start_offset);
    }
    found.found
}

struct Specifiers {
    found: Vec<Import>,
    /// Whether the program is a module, where `declare module "…"` augments another.
    module: bool,
    /// Whether it is JavaScript, where a call of `require` imports.
    javascript: bool,
}

impl Specifiers {
    fn push(&mut self, source: &StringLiteral<'_>, names: Vec<String>, augments: bool) {
        // A specifier with a lone surrogate names no file.
        if let Some(specifier) = source.value.as_str() {
            self.found.push(Import {
                at: node_span(source),
                specifier: specifier.to_owned(),
                names,
                augments,
                silenced: None,
            });
        }
    }
}

impl<'a> Visit<'a> for Specifiers {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let names = (it.specifiers.iter().flatten())
            .map(|specifier| specifier.local().name.as_str().to_owned())
            .collect();
        self.push(&it.source, names, false);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        self.push(&it.source, Vec::new(), false);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.push(&it.source, Vec::new(), false);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(source) = &it.source {
            self.push(source, Vec::new(), false);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.push(&it.source, Vec::new(), false);
        walk::walk_ts_import_type(self, it);
    }

    fn visit_ts_import_equals_declaration(&mut self, it: &TSImportEqualsDeclaration<'a>) {
        if let TSModuleReference::ExternalModuleReference(module) = &it.module_reference {
            self.push(
                &module.expression,
                vec![it.id.name.as_str().to_owned()],
                false,
            );
        }
        walk::walk_ts_import_equals_declaration(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if self.javascript
            && let Some(source) = it.common_js_require()
        {
            self.push(source, Vec::new(), false);
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_ts_external_module_declaration(&mut self, it: &TSExternalModuleDeclaration<'a>) {
        if self.module {
            self.push(&it.id, Vec::new(), true);
        }
        walk::walk_ts_external_module_declaration(self, it);
    }
}

#[cfg(test)]
mod tests;
