//! Type erasure in place: what upstream's `remove_typescript_nodes` removes, on a tree that
//! [`crate::features::first_erasure_feature`] found nothing to refuse in.

use oxc_allocator::{Allocator, TakeIn, Vec as ArenaVec};
use oxc_ast::ast::{
    AccessorProperty, ArrowFunctionExpression, CallExpression, CatchParameter, ChainElement, Class,
    ClassBody, ClassElement, Declaration, Directive, ExportDeclaration,
    ExportDefaultDeclarationKind, ExportNamedDeclaration, ExportSpecifier, Expression,
    FormalParameter, FormalParameterRest, Function, FunctionBody, FunctionType, ImportDeclaration,
    ImportDeclarationSpecifier, MethodDefinition, MethodDefinitionKind, MethodDefinitionType,
    NewExpression, Program, PropertyDefinition, PropertyDefinitionType, SimpleAssignmentTarget,
    Statement, TSModuleBlock, TSModuleReference, TaggedTemplateExpression, VariableDeclarator,
};
use oxc_ast::builder::DummyAstBuilder;
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;

pub use crate::erased_comments::ErasedComments;
use crate::instantiation::Instantiation;

mod chain;
use chain::{holds_types, links_optionally};

/// Erases the types of every node it visits.
pub struct Strip<'a> {
    allocator: &'a Allocator,
    /// Whether an import or export of types only stays, emptied, as `verbatimModuleSyntax` keeps
    /// it.
    verbatim: bool,
}

impl std::fmt::Debug for Strip<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Strip").finish_non_exhaustive()
    }
}

impl<'a> Strip<'a> {
    #[must_use]
    pub const fn new(allocator: &'a Allocator) -> Self {
        Self {
            allocator,
            verbatim: false,
        }
    }

    /// A [`Strip`] that keeps an import or export of types only as TypeScript's emit does under
    /// `verbatimModuleSyntax`, without its specifiers.
    #[must_use]
    pub const fn verbatim(allocator: &'a Allocator) -> Self {
        Self {
            allocator,
            verbatim: true,
        }
    }
}

/// Whether erasing types removes `statement` from its list: what TypeScript's emit removes, and
/// an import or export whose every specifier is a type, which upstream removes as well.
#[must_use]
pub fn is_type_only(statement: &Statement<'_>) -> bool {
    is_type_declaration(statement)
        || match statement {
            Statement::ImportDeclaration(d) => d.specifiers.as_ref().is_some_and(|specifiers| {
                !specifiers.is_empty() && specifiers.iter().all(is_type_import)
            }),
            Statement::ExportNamedDeclaration(d) => d.specifiers.iter().all(is_type_export),
            Statement::ExportFromDeclaration(d) => d.specifiers.iter().all(is_type_export),
            _ => false,
        }
}

/// Whether TypeScript's emit removes `statement`, which `verbatimModuleSyntax` keeps when only its
/// specifiers are types.
fn is_type_declaration(statement: &Statement<'_>) -> bool {
    if let Some(declaration) = statement.as_declaration() {
        return is_type_only_declaration(declaration);
    }
    match statement {
        Statement::TSNamespaceExportDeclaration(_) => true,
        Statement::ImportDeclaration(d) => d.import_kind.is_type(),
        Statement::ExportDeclaration(d) => {
            exports_only_types(d) || is_type_only_declaration(&d.declaration)
        }
        Statement::ExportNamedDeclaration(d) => d.export_kind.is_type(),
        Statement::ExportFromDeclaration(d) => d.export_kind.is_type(),
        Statement::ExportAllDeclaration(d) => d.export_kind.is_type(),
        Statement::ExportDefaultDeclaration(d) => matches!(
            d.declaration,
            ExportDefaultDeclarationKind::TSInterfaceDeclaration(_)
        ),
        _ => false,
    }
}

/// Whether `export` exports only types: acorn-typescript reads `export declare …` as an export of
/// types, which upstream erases whatever it declares.
#[must_use]
pub fn exports_only_types(export: &ExportDeclaration<'_>) -> bool {
    export.declaration.declare()
}

fn is_type_only_declaration(declaration: &Declaration<'_>) -> bool {
    match declaration {
        Declaration::TSTypeAliasDeclaration(_)
        | Declaration::TSInterfaceDeclaration(_)
        | Declaration::TSExternalModuleDeclaration(_)
        | Declaration::TSNamespaceDeclaration(_)
        | Declaration::TSGlobalDeclaration(_) => true,
        Declaration::VariableDeclaration(d) => d.declare,
        Declaration::FunctionDeclaration(f) => f.declare || f.body.is_none(),
        Declaration::ClassDeclaration(c) => c.declare,
        Declaration::TSEnumDeclaration(_) | Declaration::TSImportEqualsDeclaration(_) => false,
    }
}

/// Whether erasing types removes `element` from its class, as [`Strip`] does after the lowering.
pub(crate) fn is_type_only_element(element: &ClassElement<'_>) -> bool {
    match element {
        ClassElement::TSIndexSignature(_) => true,
        ClassElement::MethodDefinition(m) => m.value.body.is_none(),
        ClassElement::PropertyDefinition(p) => {
            p.declare || p.r#type != PropertyDefinitionType::PropertyDefinition
        }
        ClassElement::AccessorProperty(p) => p.declare || p.r#type.is_abstract(),
        ClassElement::StaticBlock(_) => false,
    }
}

/// Whether `statement` is one that TypeScript's emit for an ES module, which has no `require` and
/// no `module`, removes: `import A = require("a")`, exported or not, or `export = a`.
#[must_use]
pub fn is_erased_module_syntax(statement: &Statement<'_>) -> bool {
    let import = match statement {
        Statement::TSExportAssignment(_) => return true,
        Statement::TSImportEqualsDeclaration(import) => import,
        Statement::ExportDeclaration(export) => match &export.declaration {
            Declaration::TSImportEqualsDeclaration(import) => import,
            _ => return false,
        },
        _ => return false,
    };
    matches!(
        import.module_reference,
        TSModuleReference::ExternalModuleReference(_)
    )
}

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
}

impl ModuleErasure<'_> {
    /// Whether the emit keeps `statement`.
    fn keeps(&self, statement: &Statement<'_>) -> bool {
        !is_erased_statement(statement) || self.instantiation.instantiates(statement)
    }

    /// Records `statement` when the emit drops it.
    fn record(&mut self, statement: &Statement<'_>, kept: bool) {
        // A type-only alias that instantiates a namespace stays for the lowering, which drops it
        // as the emit does.
        let dropped = !kept || is_type_only_import_alias(statement);
        if let (true, Some(erased)) = (dropped, self.erased.as_mut()) {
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
        }
    }

    /// An erasure that records the spans of what the emit removes.
    #[must_use]
    pub const fn recording(allocator: &'a Allocator, instantiation: Instantiation) -> Self {
        Self {
            allocator,
            instantiation,
            erased: Some(Vec::new()),
        }
    }

    /// The spans of what the emit removes, in the order it met them, if it recorded them.
    #[must_use]
    pub fn erased(self) -> Vec<Span> {
        self.erased.unwrap_or_default()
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
        walk_mut::walk_program(self, it);
        self.open_prologue(&mut it.directives, &mut it.body);
    }

    fn visit_function_body(&mut self, it: &mut FunctionBody<'a>) {
        walk_mut::walk_function_body(self, it);
        self.open_prologue(&mut it.directives, &mut it.statements);
    }

    /// A namespace's body becomes a function's in the emit.
    fn visit_ts_module_block(&mut self, it: &mut TSModuleBlock<'a>) {
        walk_mut::walk_ts_module_block(self, it);
        self.open_prologue(&mut it.directives, &mut it.body);
    }

    /// What makes an emitted namespace emitted stays in it, so that the lowering emits it too.
    fn visit_statements(&mut self, it: &mut ArenaVec<'a, Statement<'a>>) {
        it.retain(|s| {
            let kept = self.keeps(s);
            self.record(s, kept);
            kept
        });
        walk_mut::walk_statements(self, it);
    }

    /// A statement's body the emit removes, as in `if (a) type T = 1;`, leaves an empty one. The
    /// emit keeps an import alias there, which acorn then refuses, and the instantiation of a
    /// namespace there is not known, so the error that refuses one stays.
    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        let undecided = match it {
            Statement::TSImportEqualsDeclaration(_) => true,
            Statement::TSNamespaceDeclaration(namespace) => !namespace.declare,
            _ => false,
        };
        if undecided || self.keeps(it) {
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

/// Whether TypeScript's emit for an ES module removes `statement`, an ambient enum among them,
/// which upstream refuses in a component's script.
pub(crate) fn is_erased_statement(statement: &Statement<'_>) -> bool {
    is_type_declaration(statement)
        || is_erased_module_syntax(statement)
        || is_ambient_enum(statement)
        || is_type_only_import_alias(statement)
}

/// Whether `statement` is `import type A = B.C`, exported or not, which TypeScript's emit removes
/// and upstream's own stripping keeps.
fn is_type_only_import_alias(statement: &Statement<'_>) -> bool {
    let declaration = match statement {
        Statement::ExportDeclaration(export) => Some(&export.declaration),
        statement => statement.as_declaration(),
    };
    matches!(declaration, Some(Declaration::TSImportEqualsDeclaration(it)) if it.import_kind.is_type())
}

/// Whether `statement` is an enum that `declare` makes ambient, exported or not.
fn is_ambient_enum(statement: &Statement<'_>) -> bool {
    let declaration = match statement {
        Statement::ExportDeclaration(export) => Some(&export.declaration),
        statement => statement.as_declaration(),
    };
    matches!(declaration, Some(Declaration::TSEnumDeclaration(it)) if it.declare)
}

fn is_type_import(specifier: &ImportDeclarationSpecifier<'_>) -> bool {
    matches!(specifier, ImportDeclarationSpecifier::ImportSpecifier(s) if s.import_kind.is_type())
}

fn is_type_export(specifier: &ExportSpecifier<'_>) -> bool {
    specifier.export_kind.is_type()
}

/// The expression inside `as`, `satisfies`, `!`, `<T>` and instantiation, if `e` is one of them.
fn inner<'a>(e: &mut Expression<'a>, allocator: &'a Allocator) -> Option<Expression<'a>> {
    let inner = match e {
        Expression::TSAsExpression(e) => &mut e.expression,
        Expression::TSSatisfiesExpression(e) => &mut e.expression,
        Expression::TSNonNullExpression(e) => &mut e.expression,
        Expression::TSTypeAssertion(e) => &mut e.expression,
        Expression::TSInstantiationExpression(e) => &mut e.expression,
        _ => return None,
    };
    Some(inner.take_in(&allocator))
}

/// [`inner`], or the expression inside a pair of parentheses: an assignment target or a chain
/// keeps none, so those inside one of its types go with it.
fn inner_or_parenthesized<'a>(
    e: &mut Expression<'a>,
    allocator: &'a Allocator,
) -> Option<Expression<'a>> {
    match e {
        Expression::ParenthesizedExpression(e) => Some(e.expression.take_in(&allocator)),
        e => inner(e, allocator),
    }
}

/// Whether [`Strip`] removes `statement` from the list that holds it.
#[must_use]
pub fn strips(statement: &Statement<'_>) -> bool {
    is_type_only(statement) || is_ambient_enum(statement)
}

impl Strip<'_> {
    /// Whether it removes `statement`.
    fn removes(&self, statement: &Statement<'_>) -> bool {
        if self.verbatim {
            is_type_declaration(statement) || is_ambient_enum(statement)
        } else {
            strips(statement)
        }
    }
}

impl<'a> VisitMut<'a> for Strip<'a> {
    fn visit_statements(&mut self, it: &mut ArenaVec<'a, Statement<'a>>) {
        it.retain(|s| !self.removes(s));
        walk_mut::walk_statements(self, it);
    }

    /// A statement's body it removes, as in `if (a) type T = 1;`, leaves an empty one.
    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        if !self.removes(it) {
            return walk_mut::walk_statement(self, it);
        }
        let b = DummyAstBuilder::new(self.allocator);
        *it = Statement::new_empty_statement(it.span(), &b);
    }

    fn visit_import_declaration_specifiers(
        &mut self,
        it: &mut ArenaVec<'a, ImportDeclarationSpecifier<'a>>,
    ) {
        it.retain(|s| !is_type_import(s));
    }

    fn visit_export_specifiers(&mut self, it: &mut ArenaVec<'a, ExportSpecifier<'a>>) {
        it.retain(|s| !is_type_export(s));
    }

    fn visit_expression(&mut self, it: &mut Expression<'a>) {
        while let Some(e) = inner(it, self.allocator) {
            *it = e;
        }
        walk_mut::walk_expression(self, it);
    }

    fn visit_simple_assignment_target(&mut self, it: &mut SimpleAssignmentTarget<'a>) {
        let expression = match it {
            SimpleAssignmentTarget::TSAsExpression(e) => &mut e.expression,
            SimpleAssignmentTarget::TSSatisfiesExpression(e) => &mut e.expression,
            SimpleAssignmentTarget::TSNonNullExpression(e) => &mut e.expression,
            SimpleAssignmentTarget::TSTypeAssertion(e) => &mut e.expression,
            _ => return walk_mut::walk_simple_assignment_target(self, it),
        };
        let mut expression = expression.take_in(&self.allocator);
        while let Some(e) = inner_or_parenthesized(&mut expression, self.allocator) {
            expression = e;
        }
        *it = match expression {
            Expression::Identifier(identifier) => {
                SimpleAssignmentTarget::AssignmentTargetIdentifier(identifier)
            }
            e if e.is_member_expression() => e.into_member_expression().into(),
            _ => unreachable!("the parser reads an assignment target"),
        };
        walk_mut::walk_simple_assignment_target(self, it);
    }

    fn visit_chain_element(&mut self, it: &mut ChainElement<'a>) {
        if let ChainElement::TSNonNullExpression(e) = it {
            let mut expression = e.expression.take_in(&self.allocator);
            while let Some(e) = inner_or_parenthesized(&mut expression, self.allocator) {
                expression = e;
            }
            *it = match expression {
                Expression::CallExpression(call) => ChainElement::CallExpression(call),
                e if e.is_member_expression() => e.into_member_expression().into(),
                _ => unreachable!("an optional chain links calls and members"),
            };
        }
        walk_mut::walk_chain_element(self, it);
    }

    fn visit_call_expression(&mut self, it: &mut CallExpression<'a>) {
        it.type_arguments = None;
        walk_mut::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &mut NewExpression<'a>) {
        it.type_arguments = None;
        walk_mut::walk_new_expression(self, it);
    }

    fn visit_tagged_template_expression(&mut self, it: &mut TaggedTemplateExpression<'a>) {
        // tsc prints in parentheses a tag's optional chain once it erased any type from the
        // tagged template.
        let erased = it.type_arguments.is_some()
            || holds_types(&it.tag)
            || it.quasi.expressions.iter().any(holds_types);
        it.type_arguments = None;
        walk_mut::walk_tagged_template_expression(self, it);
        if erased && links_optionally(&it.tag) {
            let tag = it.tag.take_in(&self.allocator);
            let span = tag.span();
            let element = match tag {
                Expression::CallExpression(call) => ChainElement::CallExpression(call),
                e => e.into_member_expression().into(),
            };
            let b = DummyAstBuilder::new(self.allocator);
            it.tag = Expression::new_chain_expression(span, element, &b);
        }
    }

    fn visit_variable_declarator(&mut self, it: &mut VariableDeclarator<'a>) {
        it.type_annotation = None;
        it.definite = false;
        walk_mut::walk_variable_declarator(self, it);
    }

    fn visit_catch_parameter(&mut self, it: &mut CatchParameter<'a>) {
        it.type_annotation = None;
        walk_mut::walk_catch_parameter(self, it);
    }

    fn visit_function(&mut self, it: &mut Function<'a>, flags: ScopeFlags) {
        it.type_parameters = None;
        it.this_param = None;
        it.return_type = None;
        walk_mut::walk_function(self, it, flags);
    }

    fn visit_arrow_function_expression(&mut self, it: &mut ArrowFunctionExpression<'a>) {
        it.type_parameters = None;
        it.return_type = None;
        walk_mut::walk_arrow_function_expression(self, it);
    }

    fn visit_formal_parameter(&mut self, it: &mut FormalParameter<'a>) {
        it.type_annotation = None;
        it.optional = false;
        it.accessibility = None;
        it.readonly = false;
        it.r#override = false;
        walk_mut::walk_formal_parameter(self, it);
    }

    fn visit_formal_parameter_rest(&mut self, it: &mut FormalParameterRest<'a>) {
        it.type_annotation = None;
        walk_mut::walk_formal_parameter_rest(self, it);
    }

    fn visit_class(&mut self, it: &mut Class<'a>) {
        it.type_parameters = None;
        it.implements.clear();
        it.r#abstract = false;
        if let Some(heritage) = &mut it.heritage {
            heritage.type_arguments = None;
        }
        walk_mut::walk_class(self, it);
    }

    fn visit_class_elements(&mut self, it: &mut ArenaVec<'a, ClassElement<'a>>) {
        it.retain(|element| !is_type_only_element(element));
        walk_mut::walk_class_elements(self, it);
    }

    fn visit_method_definition(&mut self, it: &mut MethodDefinition<'a>) {
        // A decorator on a constructor is an error that TypeScript's emit drops.
        if it.kind == MethodDefinitionKind::Constructor {
            it.decorators.clear();
        }
        it.r#type = MethodDefinitionType::MethodDefinition;
        it.accessibility = None;
        it.optional = false;
        it.r#override = false;
        walk_mut::walk_method_definition(self, it);
    }

    fn visit_accessor_property(&mut self, it: &mut AccessorProperty<'a>) {
        it.type_annotation = None;
        it.accessibility = None;
        it.definite = false;
        it.r#override = false;
        walk_mut::walk_accessor_property(self, it);
    }

    fn visit_property_definition(&mut self, it: &mut PropertyDefinition<'a>) {
        it.type_annotation = None;
        it.accessibility = None;
        it.optional = false;
        it.definite = false;
        it.readonly = false;
        it.r#override = false;
        walk_mut::walk_property_definition(self, it);
    }
}
