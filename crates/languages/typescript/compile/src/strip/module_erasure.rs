//! The erasure of a `.svelte.ts` module, as TypeScript's emit erases it before upstream reads
//! the module.

use oxc_allocator::{Allocator, ArenaBox, TakeIn, Vec as ArenaVec};
use oxc_ast::ast::{
    BindingPattern, Class, ClassBody, ClassElement, Declaration, Directive, ExportNamedDeclaration,
    Expression, FunctionBody, FunctionType, ImportDeclaration, MethodDefinition,
    MethodDefinitionKind, MethodDefinitionType, Program, Statement, TSModuleBlock,
    TSModuleReference, TSTypeName, VariableDeclarationKind,
};
use oxc_ast::builder::DummyAstBuilder;
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::{GetSpan, Span};
use rsvelte_typescript_tree::Erased;

use super::{
    constructor, is_erased_statement, is_type_export, is_type_import, is_type_only_element,
    is_type_only_import_alias,
};
use crate::build::Builder;
use crate::instantiation::Instantiation;

/// Removes from a module what TypeScript's emit removes, so that nothing analyzes it.
///
/// That is declarations and class members without a runtime meaning, `import A = require("a")` and
/// `export =`. An expression keeps its types, and an enum, a parameter property and a namespace
/// TypeScript emits are left to be lowered.
pub struct ModuleErasure<'a> {
    allocator: &'a Allocator,
    instantiation: Instantiation,
    /// The spans of the statements and the class members the emit removes, when it records them.
    erased: Option<Vec<Span>>,
    /// The spans of what the emit removes that stays in the tree for the lowering.
    left: Vec<Span>,
    /// Whether the statement list visited next is the module's or a namespace's, where the emit
    /// removes an import of a module.
    top: bool,
}

impl ModuleErasure<'_> {
    /// Whether the emit keeps `statement`.
    fn keeps(&self, statement: &Statement<'_>) -> bool {
        !is_erased_statement(statement) || self.instantiation.instantiates(statement)
    }

    /// Records `statement` when the emit drops it.
    fn record(&mut self, statement: &Statement<'_>, kept: bool) {
        // A type-only alias or an ambient declaration that instantiates a namespace stays for the
        // lowering, which drops it as the emit does.
        if kept && (is_type_only_import_alias(statement) || is_ambient(statement)) {
            self.left.push(statement.span());
        } else if let (false, Some(erased)) = (kept, self.erased.as_mut()) {
            erased.push(statement.span());
        }
    }
}

impl std::fmt::Debug for ModuleErasure<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleErasure").finish_non_exhaustive()
    }
}

impl<'a> ModuleErasure<'a> {
    /// An erasure of the module `instantiation` was decided on before anything went, since an
    /// export list in a namespace is resolved against the declarations around it.
    #[must_use]
    pub const fn new(allocator: &'a Allocator, instantiation: Instantiation) -> Self {
        Self {
            allocator,
            instantiation,
            erased: None,
            left: Vec::new(),
            top: false,
        }
    }

    /// An erasure that records the spans of what the emit removes.
    #[must_use]
    pub const fn recording(allocator: &'a Allocator, instantiation: Instantiation) -> Self {
        Self {
            allocator,
            instantiation,
            erased: Some(Vec::new()),
            left: Vec::new(),
            top: false,
        }
    }

    /// The spans of what the emit removes, in the order it met them: what the erasure took out of
    /// the tree, if it recorded it, and what it left there for the lowering.
    #[must_use]
    pub fn erased(self) -> Erased {
        Erased {
            removed: self.erased.unwrap_or_default(),
            kept: self.left,
        }
    }
}

impl<'a> ModuleErasure<'a> {
    /// A string statement that opens `statements` once what stood before it is gone is a directive
    /// of the emit, as a parser reads it.
    fn open_prologue(
        &self,
        directives: &mut ArenaVec<'a, Directive<'a>>,
        statements: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        let opening = directives.len();
        directives.extend(statements.iter_mut().map_while(|s| self.take_directive(s)));
        statements.drain(..directives.len() - opening);
    }

    /// `statement` as a directive, if it is a string statement with its source text: the string
    /// moves out, and the statement is left to be dropped.
    fn take_directive(&self, statement: &mut Statement<'a>) -> Option<Directive<'a>> {
        let Statement::ExpressionStatement(statement) = statement else {
            return None;
        };
        let span = statement.span;
        let Expression::StringLiteral(string) = &mut statement.expression else {
            return None;
        };
        // A string in parentheses is none, and its statement starts at the parenthesis.
        if string.span.start != span.start {
            return None;
        }
        let raw = string.raw?.as_str();
        let text = raw.get(1..raw.len().saturating_sub(1))?;
        let b = DummyAstBuilder::new(self.allocator);
        let string = (**string).take_in(&self.allocator);
        Some(Directive::new(span, string, text, &b))
    }
}

impl<'a> VisitMut<'a> for ModuleErasure<'a> {
    fn visit_program(&mut self, it: &mut Program<'a>) {
        self.top = true;
        walk_mut::walk_program(self, it);
        self.open_prologue(&mut it.directives, &mut it.body);
    }

    fn visit_function_body(&mut self, it: &mut FunctionBody<'a>) {
        walk_mut::walk_function_body(self, it);
        self.open_prologue(&mut it.directives, &mut it.statements);
    }

    /// The emit makes a constructor of a `static` method named `constructor`, as ts.compile does.
    fn visit_class(&mut self, it: &mut Class<'a>) {
        let erased = &mut self.erased;
        constructor::retype_static_constructors(it, false, self.allocator, |span| {
            if let Some(erased) = erased.as_mut() {
                erased.push(span);
            }
        });
        walk_mut::walk_class(self, it);
    }

    /// A namespace's body becomes a function's in the emit.
    fn visit_ts_module_block(&mut self, it: &mut TSModuleBlock<'a>) {
        let erased = &mut self.erased;
        constructor::retype_exported_classes(it, self.allocator, |span| {
            if let Some(erased) = erased.as_mut() {
                erased.push(span);
            }
        });
        self.top = true;
        walk_mut::walk_ts_module_block(self, it);
        self.open_prologue(&mut it.directives, &mut it.body);
    }

    /// What makes an emitted namespace emitted stays in it, so that the lowering emits it too.
    fn visit_statements(&mut self, it: &mut ArenaVec<'a, Statement<'a>>) {
        // Below them the emit keeps an import of a module as it is, which acorn then refuses.
        let top = std::mem::take(&mut self.top);
        it.retain(|s| {
            let kept = self.keeps(s) || (!top && imports_module(s));
            self.record(s, kept);
            kept
        });
        // What the list keeps stays, so only a statement's body reaches `visit_statement`.
        for statement in it.iter_mut() {
            walk_mut::walk_statement(self, statement);
        }
    }

    /// A statement's body the emit removes, as in `if (a) type T = 1;`, leaves an empty one. The
    /// emit keeps an alias of a name there as a `var`, and one of a module as it is, which acorn
    /// then refuses.
    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        if imports_module(it) {
            return;
        }
        if let Statement::TSImportEqualsDeclaration(import) = it
            && !import.import_kind.is_type()
        {
            let b = Builder::new(self.allocator);
            let Statement::TSImportEqualsDeclaration(import) = it.take_in(&b) else {
                unreachable!("matched as an alias");
            };
            let import = import.unbox();
            // The `import` the error that refuses an alias below the top level is labelled at
            // is gone from the emit.
            if let Some(erased) = self.erased.as_mut() {
                erased.push(Span::sized(import.span.start, "import".len() as u32));
            }
            let value = match import.module_reference {
                TSModuleReference::IdentifierReference(id) => Expression::Identifier(id),
                TSModuleReference::QualifiedName(name) => b.entity(TSTypeName::QualifiedName(name)),
                TSModuleReference::ExternalModuleReference(_) => unreachable!("kept above"),
            };
            let id = BindingPattern::BindingIdentifier(ArenaBox::new_in(import.id, &b));
            let declarator = b.declarator(id, Some(value));
            let declaration = Declaration::new_variable_declaration(
                import.span,
                VariableDeclarationKind::Var,
                b.vec([declarator]),
                false,
                &b,
            );
            *it = Statement::from(declaration);
            return;
        }
        if self.keeps(it) {
            return walk_mut::walk_statement(self, it);
        }
        self.record(it, false);
        let b = DummyAstBuilder::new(self.allocator);
        *it = Statement::new_empty_statement(it.span(), &b);
    }

    /// An import of types only is still an import.
    fn visit_import_declaration(&mut self, it: &mut ImportDeclaration<'a>) {
        if let Some(specifiers) = &mut it.specifiers {
            specifiers.retain(|s| !is_type_import(s));
        }
    }

    /// An export of types only is still an export.
    fn visit_export_named_declaration(&mut self, it: &mut ExportNamedDeclaration<'a>) {
        it.specifiers.retain(|s| !is_type_export(s));
    }

    /// A member without a runtime meaning goes, and an accessor without a body gets an empty one.
    fn visit_class_body(&mut self, it: &mut ClassBody<'a>) {
        let erased = &mut self.erased;
        it.body.retain(|element| {
            let kept = !is_type_only_element(element)
                || matches!(element, ClassElement::MethodDefinition(m) if is_bodiless_accessor(m));
            if let (false, Some(erased)) = (kept, erased.as_mut()) {
                erased.push(element.span());
            }
            kept
        });
        // An abstract method with a body stays, as a method, in TypeScript's emit.
        for element in &mut it.body {
            if let ClassElement::MethodDefinition(method) = element {
                method.r#type = MethodDefinitionType::MethodDefinition;
            }
        }
        walk_mut::walk_class_body(self, it);
    }

    fn visit_method_definition(&mut self, it: &mut MethodDefinition<'a>) {
        // A decorator on a constructor is an error that TypeScript's emit drops.
        if it.kind == MethodDefinitionKind::Constructor {
            if let Some(erased) = self.erased.as_mut() {
                erased.extend(it.decorators.iter().map(|decorator| decorator.span));
            }
            it.decorators.clear();
        }
        if is_bodiless_accessor(it) {
            let b = DummyAstBuilder::new(self.allocator);
            let (directives, statements) = (
                ArenaVec::new_in(&self.allocator),
                ArenaVec::new_in(&self.allocator),
            );
            it.value.r#type = FunctionType::FunctionExpression;
            it.value.body = Some(FunctionBody::boxed(it.span, directives, statements, &b));
        }
        walk_mut::walk_method_definition(self, it);
    }
}

fn is_bodiless_accessor(method: &MethodDefinition<'_>) -> bool {
    matches!(
        method.kind,
        MethodDefinitionKind::Get | MethodDefinitionKind::Set
    ) && method.value.body.is_none()
        && !method.r#type.is_abstract()
}

/// Whether `statement` declares something ambient, exported or not.
fn is_ambient(statement: &Statement<'_>) -> bool {
    match statement {
        Statement::ExportDeclaration(export) => export.declaration.declare(),
        statement => statement.as_declaration().is_some_and(Declaration::declare),
    }
}

/// Whether `statement` is `import A = require("a")`, exported or not, of types only or not.
fn imports_module(statement: &Statement<'_>) -> bool {
    let declaration = match statement {
        Statement::ExportDeclaration(export) => Some(&export.declaration),
        statement => statement.as_declaration(),
    };
    matches!(
        declaration,
        Some(Declaration::TSImportEqualsDeclaration(import))
            if matches!(import.module_reference, TSModuleReference::ExternalModuleReference(_))
    )
}
