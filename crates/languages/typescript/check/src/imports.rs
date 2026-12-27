//! The modules a script names, which the checker resolves.

use oxc_ast::ast::{
    ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, Program, StringLiteral, TSImportType,
};
use oxc_ast_visit::{Visit, walk};
use rsvelte_typescript_tree::node_span;

use crate::Import;

mod silenced;

/// Each module specifier `program` imports, re-exports from or loads with `import()`, in a type
/// too, by its string literal, with the names a static import binds.
/// `source` is the text `program` was read from.
#[must_use]
pub fn imports(program: &Program<'_>, source: &str) -> Vec<Import> {
    let mut found = Specifiers(Vec::new());
    found.visit_program(program);
    for import in &mut found.0 {
        import.silenced = silenced::by(&program.comments, source, import.at.start_offset);
    }
    found.0
}

struct Specifiers(Vec<Import>);

impl Specifiers {
    fn push(&mut self, source: &StringLiteral<'_>, (names, imported): (Vec<String>, Vec<String>)) {
        // A specifier with a lone surrogate names no file.
        if let Some(specifier) = source.value.as_str() {
            self.0.push(Import {
                at: node_span(source),
                specifier: specifier.to_owned(),
                names,
                imported,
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
        self.push(&it.source, (names, imported));
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        self.push(&it.source, Default::default());
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.push(&it.source, Default::default());
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(source) = &it.source {
            self.push(source, Default::default());
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.push(&it.source, Default::default());
        walk::walk_ts_import_type(self, it);
    }
}
