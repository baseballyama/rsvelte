//! The modules a script names, which the checker resolves.

use oxc_ast::ast::{
    ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, Program, Statement, StringLiteral,
    TSExternalModuleDeclaration, TSImportType,
};
use oxc_ast_visit::{Visit, walk};
use rsvelte_typescript_tree::node_span;

use crate::Import;

mod silenced;

/// Each module specifier `program` imports, re-exports from or loads with `import()`, in a type
/// too, or augments, by its string literal, with the names a static import binds.
///
/// `source` is the text `program` was read from.
#[must_use]
pub fn imports(program: &Program<'_>, source: &str) -> Vec<Import> {
    let mut found = Specifiers {
        found: Vec::new(),
        module: program.body.iter().any(Statement::is_module_declaration),
    };
    found.visit_program(program);
    for import in &mut found.found {
        import.silenced = silenced::by(&program.comments, source, import.at.start_offset);
    }
    found.found
}

struct Specifiers {
    found: Vec<Import>,
    /// Whether the program is a module, where `declare module "…"` augments another.
    module: bool,
}

impl Specifiers {
    fn push(
        &mut self,
        source: &StringLiteral<'_>,
        (names, imported): (Vec<String>, Vec<String>),
        augments: bool,
    ) {
        // A specifier with a lone surrogate names no file.
        if let Some(specifier) = source.value.as_str() {
            self.found.push(Import {
                at: node_span(source),
                specifier: specifier.to_owned(),
                names,
                imported,
                augments,
                silenced: None,
            });
        }
    }
}

impl<'a> Visit<'a> for Specifiers {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let specifiers = it.specifiers.iter().flatten();
        let names = (specifiers.clone())
            .map(|specifier| specifier.local().name.as_str().to_owned())
            .collect();
        let imported = (specifiers.filter_map(|specifier| match specifier {
            ImportDeclarationSpecifier::ImportSpecifier(specifier) => {
                Some(specifier.imported.name())
            }
            _ => None,
        }))
        .map(|name| name.as_str().to_owned())
        .collect();
        self.push(&it.source, (names, imported), false);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        self.push(&it.source, Default::default(), false);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.push(&it.source, Default::default(), false);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(source) = &it.source {
            self.push(source, Default::default(), false);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.push(&it.source, Default::default(), false);
        walk::walk_ts_import_type(self, it);
    }

    fn visit_ts_external_module_declaration(&mut self, it: &TSExternalModuleDeclaration<'a>) {
        if self.module {
            self.push(&it.id, Default::default(), true);
        }
        walk::walk_ts_external_module_declaration(self, it);
    }
}
