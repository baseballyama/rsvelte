//! The types another module exports, for a document that imports it, read once per file.

use std::path::Path;

use oxc_ast::ast::{BindingPattern, Declaration, ModuleExportName, Statement};
use oxc_semantic::SymbolId;
use oxc_span::SourceType;
use rsvelte_kernel::computation::file_facts::FileFact;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_semantic::semantic::Semantic;
use rsvelte_typescript_tree::Tree;
use rustc_hash::FxHashMap;

use super::declared::{Declared, Exported, Imports};
use crate::rule::File;

/// The document's imports, resolved by the host.
pub(super) struct Imported<'f, 'a>(pub(super) &'f File<'a>);

impl Imports for Imported<'_, '_> {
    fn export(&self, specifier: &str, name: &str) -> Option<Exported> {
        let path = self.0.resolve_import(specifier)?;
        self.0
            .files()
            .get::<ExportedTypes>(&path)
            .get(name)
            .copied()
    }
}

/// The types of a JavaScript or TypeScript module's exports, by name: what the module declares
/// itself, not what it exports from another. A file that is no such module, or does not parse,
/// exports none.
struct ExportedTypes;

impl FileFact for ExportedTypes {
    type Output = FxHashMap<String, Exported>;

    const NAME: &'static str = "svelte.lint.exported_types";

    fn read(path: &Path) -> Self::Output {
        let mut exports = FxHashMap::default();
        let Ok(source_type) = SourceType::from_path(path) else {
            return exports;
        };
        let Some(source) = std::fs::read_to_string(path).ok() else {
            return exports;
        };
        let Ok(end) = u32::try_from(source.len()) else {
            return exports;
        };
        let Ok((tree, program)) = Tree::build(&source, |builder| {
            builder
                .program(Span::new(0, end), source_type)
                .map_err(Into::into)
        }) else {
            return exports;
        };
        let semantic = Semantic::program(tree, program);
        let declared = Declared::new(&semantic, None);
        let mut add = |name: &str, symbol: Option<SymbolId>| {
            if let Some(symbol) = symbol {
                exports.insert(name.to_owned(), declared.exported(symbol));
            }
        };
        for statement in &semantic.tree().get_program(program).body {
            match statement {
                Statement::ExportDeclaration(export) => match &export.declaration {
                    Declaration::FunctionDeclaration(function) => {
                        if let Some(id) = &function.id {
                            add(&id.name, id.symbol_id.get());
                        }
                    }
                    Declaration::VariableDeclaration(variables) => {
                        for declarator in &variables.declarations {
                            if let BindingPattern::BindingIdentifier(id) = &declarator.id {
                                add(&id.name, id.symbol_id.get());
                            }
                        }
                    }
                    _ => {}
                },
                Statement::ExportNamedDeclaration(export) => {
                    for specifier in &export.specifiers {
                        let ModuleExportName::IdentifierReference(local) = &specifier.local else {
                            continue;
                        };
                        let symbol = local.reference_id.get().and_then(|reference| {
                            semantic.scoping().get_reference(reference).symbol_id()
                        });
                        add(&specifier.exported.name(), symbol);
                    }
                }
                _ => {}
            }
        }
        exports
    }
}
