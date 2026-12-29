//! The names a TypeScript program exports twice, which acorn rejects in the JavaScript a bundler
//! leaves of it, and oxc's parser does not check, as TypeScript repeats a name for an overload or
//! a merged declaration.

use oxc_ast::ast::{
    Declaration, ExportDefaultDeclarationKind, ExportSpecifier, Program, Statement,
    TSModuleReference,
};
use oxc_span::GetSpan;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{SyntaxError, TypescriptEslintAt};
use rustc_hash::FxHashSet;

use super::Semantic;

impl Semantic {
    /// acorn's error at the first name a TypeScript program exports again, for a host whose
    /// compiler reads with acorn what erasing the types leaves. acorn-typescript does not check it.
    #[must_use]
    pub fn acorn_duplicate_export(&self) -> Option<SyntaxError> {
        if !self.tree().erases_typescript() {
            return None;
        }
        let (at, name) = (self.tree().programs())
            .filter(|(_, program)| program.source_type.is_typescript())
            .find_map(|(_, program)| exported_again(program))?;
        let message = format!("Duplicated export '{name}'");
        Some(SyntaxError {
            diagnostic: Diagnostic::error("parse_error", message, Span::new(at, at)),
            acorn_stops_at: None,
            acorn_head_before_stop: None,
            typescript_code: None,
            redeclared_at: None,
            typescript_eslint_at: TypescriptEslintAt::Label,
        })
    }
}

/// Where `program` first exports a value's name again, and the name.
fn exported_again<'a>(program: &'a Program<'_>) -> Option<(u32, &'a str)> {
    let mut exported = FxHashSet::default();
    let mut again = None;
    let mut export = |at: u32, name: &'a str| {
        if !exported.insert(name) && again.is_none() {
            again = Some((at, name));
        }
    };
    for statement in &program.body {
        match statement {
            Statement::ExportDeclaration(export_declaration) => {
                declared_values(&export_declaration.declaration, &mut export);
            }
            Statement::ExportNamedDeclaration(list) if list.export_kind.is_value() => {
                specified_values(&list.specifiers, &mut export);
            }
            Statement::ExportFromDeclaration(from) if from.export_kind.is_value() => {
                specified_values(&from.specifiers, &mut export);
            }
            Statement::ExportDefaultDeclaration(default) => match &default.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(function)
                    if function.body.is_none() => {}
                ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {}
                _ => export(default.span.start, "default"),
            },
            Statement::ExportAllDeclaration(all) if all.export_kind.is_value() => {
                if let Some(name) = &all.exported {
                    export(name.span().start, name.name().as_str());
                }
            }
            _ => {}
        }
    }
    again
}

/// Calls `export` with each value name `declaration` binds, and where it is named. A type, an
/// ambient declaration, an overload signature, an enum and a namespace bind no value acorn sees
/// twice: the emit drops the first ones and merges the others.
fn declared_values<'a>(declaration: &'a Declaration<'_>, export: &mut impl FnMut(u32, &'a str)) {
    match declaration {
        Declaration::VariableDeclaration(variables) if !variables.declare => {
            for declarator in &variables.declarations {
                for id in declarator.id.get_binding_identifiers() {
                    export(id.span.start, id.name.as_str());
                }
            }
        }
        Declaration::FunctionDeclaration(function)
            if !function.declare && function.body.is_some() =>
        {
            if let Some(id) = &function.id {
                export(id.span.start, id.name.as_str());
            }
        }
        Declaration::ClassDeclaration(class) if !class.declare => {
            if let Some(id) = &class.id {
                export(id.span.start, id.name.as_str());
            }
        }
        // The emit writes `export import A = B.C` as `export var A = B.C`.
        Declaration::TSImportEqualsDeclaration(import)
            if import.import_kind.is_value()
                && !matches!(
                    import.module_reference,
                    TSModuleReference::ExternalModuleReference(_)
                ) =>
        {
            export(import.id.span.start, import.id.name.as_str());
        }
        _ => {}
    }
}

/// Calls `export` with the name each value specifier of `specifiers` exports, and where.
fn specified_values<'a>(
    specifiers: &'a [ExportSpecifier<'_>],
    export: &mut impl FnMut(u32, &'a str),
) {
    for specifier in specifiers {
        if specifier.export_kind.is_value() {
            export(
                specifier.exported.span().start,
                specifier.exported.name().as_str(),
            );
        }
    }
}
