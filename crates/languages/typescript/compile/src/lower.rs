//! TypeScript's emit of an enum and of a namespace it keeps (6.0.3, `transformers/ts.ts`).
//!
//! It writes `var N;`, then `(function (N) { … })(N || (N = {}));`, with what the body exports
//! assigned to the parameter and every read of an exported variable read through it. Both
//! TypeScript hosts lower with it: `ts.compile` before it erases the types, and a `.svelte.ts`
//! module before oxc's transform erases them.

use oxc_allocator::{Allocator, ArenaBox, ArenaVec, TakeIn};
use oxc_ast::ast::{
    AssignmentTarget, AssignmentTargetMaybeDefault, AssignmentTargetProperty, BlockStatement,
    Declaration, ExportDefaultDeclarationKind, Expression, Function, FunctionBody, FunctionType,
    IdentifierReference, LogicalOperator, ObjectProperty, Program, PropertyKey,
    SimpleAssignmentTarget, Statement, TSEnumDeclaration, TSModuleReference,
    TSNamespaceDeclaration, TSNamespaceDeclarationBody, TSType, TSTypeAnnotation, TSTypeName,
    TSTypeParameterDeclaration, TSTypeParameterInstantiation, VariableDeclarationKind,
};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::{SPAN, Span};
use oxc_syntax::node::NodeId;
use oxc_syntax::scope::{ScopeFlags, ScopeId};
use oxc_syntax::symbol::SymbolFlags;
use rustc_hash::FxHashSet;

use crate::build::Builder;

mod census;
mod enums;
mod evaluate;
#[cfg(test)]
mod tests;

use census::Census;

/// Lowers each enum and each namespace TypeScript emits in `program`, which still has its types.
///
/// Returns the scoping of the lowered program when it lowered anything, each emitted function in
/// the scope of the body it runs, so that a later pass need not analyze the tree again.
pub fn lower<'a>(allocator: &'a Allocator, program: &mut Program<'a>) -> Option<Scoping> {
    if !census::has_runtime_declaration(program) {
        return None;
    }
    // The evaluation reads the declarations of what an initializer names.
    let semantic = (SemanticBuilder::new().with_build_nodes(true))
        .build(program)
        .semantic;
    let values = evaluate::member_values(&semantic);
    let scoping = semantic.into_scoping();
    let census = Census::new(&scoping, program, values);
    let mut lowering = Lowering {
        b: Builder::new(allocator),
        scoping,
        census,
        containers: Vec::new(),
        bodies: Vec::new(),
        top_level: false,
        kind: VariableDeclarationKind::Var,
    };
    lowering.visit_program(program);
    let Lowering {
        mut scoping,
        bodies,
        ..
    } = lowering;
    for scope in bodies {
        let flags = scoping.scope_flags_mut(scope);
        *flags = (*flags & ScopeFlags::StrictMode) | ScopeFlags::Function;
    }
    Some(scoping)
}

/// Where a lowered enum or namespace puts its object.
#[derive(Clone, Copy)]
enum Export<'a> {
    No,
    /// `export var N;` in the file.
    Module,
    /// A member of the namespace whose parameter is this: `N = P.N || (P.N = {})`.
    Namespace(&'a str),
}

/// An enum or a namespace whose body is being lowered.
struct Container<'a> {
    /// The parameter its body reads its object through.
    parameter: &'a str,
    scope: ScopeId,
    is_enum: bool,
}

struct Lowering<'a> {
    b: Builder<'a>,
    scoping: Scoping,
    census: Census<'a>,
    containers: Vec<Container<'a>>,
    /// The scopes of the enum and namespace bodies, which the emitted functions now own.
    bodies: Vec<ScopeId>,
    /// Whether the statement list visited next is the file's, where TypeScript declares with
    /// `var`.
    top_level: bool,
    /// What the statement list being lowered declares an enum or a namespace with.
    kind: VariableDeclarationKind,
}

impl<'a> Lowering<'a> {
    /// The scope of the block an enum or a namespace that is a statement's body becomes, between
    /// its body's scope and the scope around it; a `let` of its name moves into the block, and a
    /// `var` to the scope it hoists to.
    fn block_scope(&mut self, statement: &Statement<'a>) -> ScopeId {
        let (body, symbol) = match statement {
            Statement::TSEnumDeclaration(e) => (e.body.scope_id(), e.id.symbol_id()),
            Statement::TSNamespaceDeclaration(n) => (n.scope_id(), n.id.symbol_id()),
            _ => unreachable!("only an enum or a namespace is lowered as a statement's body"),
        };
        let outer = (self.scoping.scope_parent_id(body)).expect("a body is in the program");
        let strict = self.scoping.scope_flags(outer) & ScopeFlags::StrictMode;
        let block = self.scoping.add_scope(Some(outer), NodeId::DUMMY, strict);
        self.scoping.change_scope_parent_id(body, Some(block));
        let to = match self.kind {
            VariableDeclarationKind::Var => (self.scoping.scope_ancestors(outer))
                .find(|&scope| self.scoping.scope_flags(scope).is_var())
                .expect("the program is a var scope"),
            _ => block,
        };
        if to != outer {
            self.scoping.move_binding_by_symbol_id(outer, to, symbol);
        }
        block
    }

    fn emits(&self, namespace: &TSNamespaceDeclaration<'a>) -> bool {
        self.census.emits(namespace)
    }

    /// Whether `statement` holds an enum or a namespace this lowering rewrites.
    fn lowers(&self, statement: &Statement<'a>) -> bool {
        let declaration = match statement {
            Statement::ExportDeclaration(export) => &export.declaration,
            statement => match statement.as_declaration() {
                Some(declaration) => declaration,
                None => return false,
            },
        };
        match declaration {
            Declaration::TSEnumDeclaration(e) => !e.declare,
            Declaration::TSNamespaceDeclaration(n) => self.emits(n),
            _ => false,
        }
    }

    /// The statements of `list` lowered, `exports_to` the parameter of the namespace whose body it
    /// is, where `export` assigns to it.
    fn lower_list(
        &mut self,
        list: &mut ArenaVec<'a, Statement<'a>>,
        kind: VariableDeclarationKind,
        exports_to: Option<&'a str>,
    ) {
        let outer = std::mem::replace(&mut self.kind, kind);
        if exports_to.is_none() && !list.iter().any(|s| self.lowers(s)) {
            walk_mut::walk_statements(self, list);
        } else {
            // The names an emitted enum, namespace, class or function has already declared here.
            let mut declared = FxHashSet::default();
            let statements = list.take_in(&self.b);
            for statement in statements {
                self.lower_statement(statement, exports_to, &mut declared, list);
            }
        }
        self.kind = outer;
    }

    fn lower_statement(
        &mut self,
        statement: Statement<'a>,
        exports_to: Option<&'a str>,
        declared: &mut FxHashSet<&'a str>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        match statement {
            Statement::TSEnumDeclaration(e) if !e.declare => {
                let at = (e.span, Export::No);
                self.lower_enum(e, at, declared, out);
            }
            Statement::TSNamespaceDeclaration(n) if self.emits(&n) => {
                let at = (n.span, Export::No);
                self.lower_namespace(n, at, declared, out);
            }
            Statement::ExportDeclaration(export) => {
                let export = export.unbox();
                let to = exports_to.map_or(Export::Module, Export::Namespace);
                match export.declaration {
                    Declaration::TSEnumDeclaration(e) if !e.declare => {
                        self.lower_enum(e, (export.span, to), declared, out);
                    }
                    Declaration::TSNamespaceDeclaration(n) if self.emits(&n) => {
                        self.lower_namespace(n, (export.span, to), declared, out);
                    }
                    declaration => match exports_to {
                        None => {
                            record(&declaration, declared);
                            let mut statement = Statement::new_export_declaration(
                                export.span,
                                declaration,
                                &self.b,
                            );
                            self.visit_statement(&mut statement);
                            out.push(statement);
                        }
                        Some(parameter) => {
                            self.export_member(declaration, export.span, parameter, declared, out);
                        }
                    },
                }
            }
            // A namespace exports through its object, and an ES module has no `require`.
            Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::ImportDeclaration(_)
                if exports_to.is_some() => {}
            Statement::TSImportEqualsDeclaration(import) if exports_to.is_some() => {
                let import = import.unbox();
                if let Some(value) =
                    self.alias_value(import.import_kind.is_type(), import.module_reference)
                {
                    out.push(self.b.var(&import.id.name, value));
                }
            }
            mut statement => {
                let default = match &statement {
                    Statement::ExportDefaultDeclaration(export) => match &export.declaration {
                        ExportDefaultDeclarationKind::FunctionDeclaration(f) => f.id.as_ref(),
                        ExportDefaultDeclarationKind::ClassDeclaration(c) => c.id.as_ref(),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(id) = default {
                    declared.insert(id.name.as_str());
                } else if let Some(declaration) = statement.as_declaration() {
                    record(declaration, declared);
                }
                self.visit_statement(&mut statement);
                out.push(statement);
            }
        }
    }

    /// `declaration`, exported from the namespace whose parameter is `parameter`.
    fn export_member(
        &mut self,
        declaration: Declaration<'a>,
        span: Span,
        parameter: &'a str,
        declared: &mut FxHashSet<&'a str>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        match declaration {
            Declaration::VariableDeclaration(mut variables) if !variables.declare => {
                // A destructured name keeps its own binding, read once into the object.
                let mut assignments = Vec::new();
                let mut kept = Vec::new();
                for mut declarator in variables.declarations.take_in(&self.b) {
                    let Some(mut init) = declarator.init.take() else {
                        continue;
                    };
                    self.visit_expression(&mut init);
                    if let Some(name) = declarator.id.get_binding_identifier() {
                        let target = self.b.member(self.b.id(parameter), &name.name);
                        assignments.push(self.b.assign_member(target, init));
                    } else {
                        // Its defaults and computed keys read what the namespace exports too.
                        self.visit_binding_pattern(&mut declarator.id);
                        for name in declarator.id.get_binding_identifiers() {
                            let target = self.b.member(self.b.id(parameter), &name.name);
                            let value = self.b.id(&name.name);
                            assignments.push(self.b.assign_member(target, value));
                        }
                        declarator.type_annotation = None;
                        declarator.init = Some(init);
                        kept.push(declarator);
                    }
                }
                if !kept.is_empty() {
                    variables.declarations = self.b.vec(kept);
                    out.push(Statement::VariableDeclaration(variables));
                }
                if !assignments.is_empty() {
                    // At the declaration's span, so its comments print before it as TypeScript's
                    // `setTextRange` keeps them.
                    let assignments = self.b.comma_list(assignments);
                    out.push(Statement::new_expression_statement(
                        span,
                        assignments,
                        &self.b,
                    ));
                }
            }
            Declaration::FunctionDeclaration(mut function)
                if !function.declare && function.body.is_some() =>
            {
                let name = function.id.as_ref().map(|id| id.name.as_str());
                let name = self
                    .b
                    .str(name.expect("a function in a namespace is named"));
                declared.insert(name);
                self.visit_function(&mut function, ScopeFlags::Function);
                out.push(Statement::FunctionDeclaration(function));
                out.push(self.member_assignment(parameter, name));
            }
            Declaration::ClassDeclaration(mut class) if !class.declare => {
                let name = class.id.as_ref().map(|id| id.name.as_str());
                let name = self.b.str(name.expect("a class in a namespace is named"));
                declared.insert(name);
                self.visit_class(&mut class);
                out.push(Statement::ClassDeclaration(class));
                out.push(self.member_assignment(parameter, name));
            }
            Declaration::TSImportEqualsDeclaration(import) => {
                let import = import.unbox();
                if let Some(value) =
                    self.alias_value(import.import_kind.is_type(), import.module_reference)
                {
                    let target = self.b.member(self.b.id(parameter), &import.id.name);
                    out.push(self.b.statement(self.b.assign_member(target, value)));
                }
            }
            // Types, ambient declarations, and namespaces TypeScript does not emit.
            _ => {}
        }
    }

    fn member_assignment(&self, parameter: &str, name: &str) -> Statement<'a> {
        let target = self.b.member(self.b.id(parameter), name);
        self.b
            .statement(self.b.assign_member(target, self.b.id(name)))
    }

    /// What `import A = B.C` gives `A`; nothing for a type or for `require`, which an ES module
    /// does not have.
    fn alias_value(
        &mut self,
        type_only: bool,
        reference: TSModuleReference<'a>,
    ) -> Option<Expression<'a>> {
        if type_only {
            return None;
        }
        let mut value = match reference {
            TSModuleReference::ExternalModuleReference(_) => return None,
            TSModuleReference::IdentifierReference(id) => Expression::Identifier(id),
            TSModuleReference::QualifiedName(name) => self.entity(TSTypeName::QualifiedName(name)),
        };
        self.visit_expression(&mut value);
        Some(value)
    }

    fn entity(&self, name: TSTypeName<'a>) -> Expression<'a> {
        match name {
            TSTypeName::IdentifierReference(id) => Expression::Identifier(id),
            TSTypeName::QualifiedName(name) => {
                let name = name.unbox();
                let object = self.entity(name.left);
                self.b.member(object, &name.right.name)
            }
            TSTypeName::ThisExpression(this) => Expression::ThisExpression(this),
        }
    }

    /// The `var` or `let` TypeScript declares before the first emitted declaration of `name` in a
    /// statement list.
    fn declare_object(
        &self,
        name: &'a str,
        (span, export): (Span, Export<'a>),
        declared: &mut FxHashSet<&'a str>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        if !declared.insert(name) {
            return;
        }
        let declarator = self.b.declarator(self.b.binding(name), None);
        let declaration = Declaration::new_variable_declaration(
            span,
            self.kind,
            self.b.vec([declarator]),
            false,
            &self.b,
        );
        out.push(match export {
            Export::Module => Statement::new_export_declaration(span, declaration, &self.b),
            Export::No | Export::Namespace(_) => Statement::from(declaration),
        });
    }

    /// The call TypeScript runs a body in, which merges into the object `name` already holds; the
    /// function takes over `scope`, the scope of the body.
    fn call_with_object(
        &mut self,
        name: &'a str,
        parameter: &'a str,
        (span, export): (Span, Export<'a>),
        (body, scope): (ArenaBox<'a, FunctionBody<'a>>, ScopeId),
    ) -> Statement<'a> {
        let empty = || self.b.object([]);
        let object = match export {
            Export::Namespace(parent) => {
                let member = || self.b.member(self.b.id(parent), name);
                let created = self.b.assign_member(member(), empty());
                let object = self.b.logical(member(), LogicalOperator::Or, created);
                self.b.assign_name(name, object)
            }
            Export::No | Export::Module => {
                let created = self.b.assign_name(name, empty());
                self.b
                    .logical(self.b.id(name), LogicalOperator::Or, created)
            }
        };
        let function = Function::boxed(
            SPAN,
            FunctionType::FunctionExpression,
            None,
            false,
            false,
            false,
            None,
            None,
            self.b.parameters([parameter]),
            None,
            Some(body),
            &self.b,
        );
        function.scope_id.set(Some(scope));
        self.bodies.push(scope);
        let callee = self
            .b
            .parenthesized(Expression::FunctionExpression(function));
        Statement::new_expression_statement(span, self.b.call(callee, [object]), &self.b)
    }

    fn lower_namespace(
        &mut self,
        namespace: ArenaBox<'a, TSNamespaceDeclaration<'a>>,
        at: (Span, Export<'a>),
        declared: &mut FxHashSet<&'a str>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        let namespace = namespace.unbox();
        let name = self.b.str(&namespace.id.name);
        let scope = namespace.scope_id();
        let parameter = (self.census.renamed(scope)).map_or(name, |renamed| self.b.str(renamed));
        self.declare_object(name, at, declared, out);
        self.containers.push(Container {
            parameter,
            scope,
            is_enum: false,
        });
        let body = match namespace.body {
            TSNamespaceDeclarationBody::TSModuleBlock(block) => {
                let mut block = block.unbox();
                let let_ = VariableDeclarationKind::Let;
                self.lower_list(&mut block.body, let_, Some(parameter));
                FunctionBody::boxed(SPAN, block.directives, block.body, &self.b)
            }
            // The inner names of `namespace A.B` are declared as the outer one is.
            TSNamespaceDeclarationBody::TSNamespaceDeclaration(inner) => {
                let mut statements = ArenaVec::new_in(&self.b);
                let mut inner_declared = FxHashSet::default();
                let at = (inner.span, Export::Namespace(parameter));
                self.lower_namespace(inner, at, &mut inner_declared, &mut statements);
                FunctionBody::boxed(SPAN, [], statements, &self.b)
            }
        };
        self.containers.pop();
        out.push(self.call_with_object(name, parameter, at, (body, scope)));
    }

    fn lower_enum(
        &mut self,
        declaration: ArenaBox<'a, TSEnumDeclaration<'a>>,
        at: (Span, Export<'a>),
        declared: &mut FxHashSet<&'a str>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        let mut declaration = declaration.unbox();
        let name = self.b.str(&declaration.id.name);
        let scope = declaration.body.scope_id();
        // An enum has no locals for TypeScript to rename its parameter after.
        let parameter = name;
        self.declare_object(name, at, declared, out);
        self.containers.push(Container {
            parameter,
            scope,
            is_enum: true,
        });
        let members = declaration.body.members.take_in(&self.b);
        let statements = self.enum_members(members, scope, parameter);
        self.containers.pop();
        let body = FunctionBody::boxed(SPAN, [], statements, &self.b);
        out.push(self.call_with_object(name, parameter, at, (body, scope)));
    }

    /// The object TypeScript reads `id` through, if `id` names what an enum or a namespace around
    /// it exports.
    fn qualifier(&self, id: &IdentifierReference<'a>) -> Option<&'a str> {
        if self.containers.is_empty() {
            return None;
        }
        let symbol =
            (id.reference_id.get()).and_then(|r| self.scoping.get_reference(r).symbol_id());
        for container in self.containers.iter().rev() {
            if let Some(symbol) = symbol {
                let declared_in = self.scoping.symbol_scope_id(symbol);
                if census::within(&self.scoping, declared_in, container.scope) {
                    let exported = declared_in == container.scope
                        && if container.is_enum {
                            self.scoping
                                .symbol_flags(symbol)
                                .contains(SymbolFlags::EnumMember)
                        } else {
                            self.census.exports_variable(symbol)
                        };
                    return exported.then_some(container.parameter);
                }
            }
            let merged = self.census.merged(container.scope);
            if merged.is_some_and(|names| names.contains(id.name.as_str())) {
                return Some(container.parameter);
            }
        }
        None
    }
}

/// Records the name `declaration` declares at runtime, which TypeScript's first `var` of a merged
/// enum or namespace then does not declare again.
fn record<'a>(declaration: &Declaration<'a>, declared: &mut FxHashSet<&'a str>) {
    let id = match declaration {
        Declaration::FunctionDeclaration(f) if !f.declare => f.id.as_ref(),
        Declaration::ClassDeclaration(c) if !c.declare => c.id.as_ref(),
        _ => None,
    };
    if let Some(id) = id {
        declared.insert(id.name.as_str());
    }
}

impl<'a> VisitMut<'a> for Lowering<'a> {
    fn visit_program(&mut self, it: &mut Program<'a>) {
        self.top_level = true;
        self.visit_statements(&mut it.body);
    }

    fn visit_statements(&mut self, it: &mut ArenaVec<'a, Statement<'a>>) {
        let kind = if std::mem::take(&mut self.top_level) {
            VariableDeclarationKind::Var
        } else {
            VariableDeclarationKind::Let
        };
        self.lower_list(it, kind, None);
    }

    /// An enum or a namespace that is a statement's body, as in `if (a) enum E {}`, becomes a
    /// block, declared as its statement list declares.
    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        if !self.lowers(it) {
            return walk_mut::walk_statement(self, it);
        }
        let block_scope = self.block_scope(it);
        let statement = it.take_in(&self.b);
        let mut body = ArenaVec::new_in(&self.b);
        self.lower_statement(statement, None, &mut FxHashSet::default(), &mut body);
        let block = BlockStatement::boxed(SPAN, body, &self.b);
        block.scope_id.set(Some(block_scope));
        *it = Statement::BlockStatement(block);
    }

    fn visit_expression(&mut self, it: &mut Expression<'a>) {
        if let Expression::Identifier(id) = it
            && let Some(parameter) = self.qualifier(id)
        {
            *it = self.b.member(self.b.id(parameter), &id.name);
            return;
        }
        walk_mut::walk_expression(self, it);
    }

    fn visit_simple_assignment_target(&mut self, it: &mut SimpleAssignmentTarget<'a>) {
        if let SimpleAssignmentTarget::AssignmentTargetIdentifier(id) = it
            && let Some(parameter) = self.qualifier(id)
        {
            let member = self.b.member(self.b.id(parameter), &id.name);
            *it = SimpleAssignmentTarget::from(member.into_member_expression());
            return;
        }
        walk_mut::walk_simple_assignment_target(self, it);
    }

    /// A shorthand target names an exported variable, which lives on the object: `{ a: N.a } = o`.
    fn visit_assignment_target_property(&mut self, it: &mut AssignmentTargetProperty<'a>) {
        if let AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(property) = it
            && let Some(parameter) = self.qualifier(&property.binding)
        {
            let property = property.as_mut();
            let name = self.b.str(&property.binding.name);
            let member = self.b.member(self.b.id(parameter), name);
            let target = AssignmentTarget::from(member.into_member_expression());
            let binding = match property.init.take() {
                Some(mut init) => {
                    self.visit_expression(&mut init);
                    AssignmentTargetMaybeDefault::new_assignment_target_with_default(
                        SPAN, target, init, &self.b,
                    )
                }
                None => AssignmentTargetMaybeDefault::from(target),
            };
            let key = PropertyKey::new_static_identifier(SPAN, name, &self.b);
            *it = AssignmentTargetProperty::new_assignment_target_property_property(
                SPAN, key, binding, &self.b,
            );
            return;
        }
        walk_mut::walk_assignment_target_property(self, it);
    }

    /// A shorthand whose value now reads the object can no longer be written short.
    fn visit_object_property(&mut self, it: &mut ObjectProperty<'a>) {
        walk_mut::walk_object_property(self, it);
        if it.shorthand && !matches!(it.value, Expression::Identifier(_)) {
            it.shorthand = false;
        }
    }

    // Only a statement list lowers an enum or a namespace; the others stay for the erasure.
    fn visit_ts_enum_declaration(&mut self, _: &mut TSEnumDeclaration<'a>) {}

    fn visit_ts_namespace_declaration(&mut self, _: &mut TSNamespaceDeclaration<'a>) {}

    // A type names no value the lowering rewrites.
    fn visit_ts_type(&mut self, _: &mut TSType<'a>) {}

    fn visit_ts_type_annotation(&mut self, _: &mut TSTypeAnnotation<'a>) {}

    fn visit_ts_type_parameter_declaration(&mut self, _: &mut TSTypeParameterDeclaration<'a>) {}

    fn visit_ts_type_parameter_instantiation(&mut self, _: &mut TSTypeParameterInstantiation<'a>) {}
}
