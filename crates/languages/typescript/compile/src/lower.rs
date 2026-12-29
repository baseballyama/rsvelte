//! TypeScript's emit of an enum and of a namespace it keeps (6.0.3, `transformers/ts.ts`).
//!
//! It writes `var N;`, then `(function (N) { … })(N || (N = {}));`, with what the body exports
//! assigned to the parameter and every read of an exported variable read through it. Both
//! TypeScript hosts lower with it: `ts.compile` before it erases the types, and a `.svelte.ts`
//! module before oxc's transform erases them.

use oxc_allocator::{Allocator, ArenaBox, ArenaVec, TakeIn};
use oxc_ast::ast::{
    AssignmentTarget, AssignmentTargetMaybeDefault, AssignmentTargetProperty, BindingIdentifier,
    BlockStatement, Declaration, ExportDefaultDeclarationKind, Expression, Function, FunctionBody,
    FunctionType, IdentifierReference, LogicalOperator, ObjectProperty, Program, PropertyKey,
    SimpleAssignmentTarget, Statement, TSEnumDeclaration, TSImportEqualsDeclaration,
    TSModuleReference, TSNamespaceDeclaration, TSType, TSTypeAnnotation,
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
mod globals;
mod namespaces;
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
    globals::Globals::new(allocator).visit_program(program);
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
        temporaries: Vec::new(),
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
    /// The names the namespace body being lowered reads its exported patterns through, which
    /// TypeScript declares with one `var` at the body's top.
    temporaries: Vec<&'a str>,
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
        match statement {
            Statement::ExportDeclaration(export) => self.lowers_declaration(&export.declaration),
            statement => statement
                .as_declaration()
                .is_some_and(|it| self.lowers_declaration(it)),
        }
    }

    fn lowers_declaration(&self, declaration: &Declaration<'a>) -> bool {
        match declaration {
            Declaration::TSEnumDeclaration(e) => !e.declare,
            Declaration::TSNamespaceDeclaration(n) => self.emits(n),
            // Anywhere in a namespace, an alias of a name is written as its namespace writes one.
            Declaration::TSImportEqualsDeclaration(import) => {
                self.namespace().is_some() && aliases_name(import)
            }
            _ => false,
        }
    }

    /// The parameter of the innermost namespace being lowered.
    fn namespace(&self) -> Option<&'a str> {
        (self.containers.iter().rev())
            .find(|container| !container.is_enum)
            .map(|c| c.parameter)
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
                    // An alias exported from a block exports to the namespace around it.
                    declaration @ Declaration::TSImportEqualsDeclaration(_)
                        if exports_to.is_none()
                            && let Some(parameter) = self.namespace()
                            && self.lowers_declaration(&declaration) =>
                    {
                        self.export_member(declaration, export.span, parameter, declared, out);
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
            // TypeScript exports a class a namespace exports as its default under the class's
            // name, or a name it makes for one without.
            Statement::ExportDefaultDeclaration(export)
                if let Some(parameter) = exports_to
                    && matches!(
                        export.declaration,
                        ExportDefaultDeclarationKind::ClassDeclaration(_)
                    ) =>
            {
                let export = export.unbox();
                let ExportDefaultDeclarationKind::ClassDeclaration(mut class) = export.declaration
                else {
                    unreachable!("matched as a class");
                };
                if class.id.is_none()
                    && let Some(name) = self.census.default_name(&class)
                {
                    class.id = Some(BindingIdentifier::new(SPAN, self.b.str(name), &self.b));
                }
                let declaration = Declaration::ClassDeclaration(class);
                self.export_member(declaration, export.span, parameter, declared, out);
            }
            Statement::TSImportEqualsDeclaration(import)
                if exports_to.is_some()
                    || (self.namespace().is_some() && aliases_name(&import)) =>
            {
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

    /// The `var` or `let` TypeScript declares before the first emitted declaration of `name` in a
    /// statement list, if this is the first. It has no width at the declaration's start: its
    /// comments are those before the declaration, since TypeScript writes it on a line of its own.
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
        let span = Span::empty(span.start);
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
            // oxc resolves no value reference to a type-only alias, which TypeScript reads as a
            // member all the same.
            let alias = (self.scoping).get_binding(container.scope, id.name);
            if symbol.is_none() && alias.is_some_and(|alias| self.census.exports_variable(alias)) {
                return Some(container.parameter);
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
        // An alias stays the body, as the `var` or the assignment TypeScript writes for it.
        let alias = match &*it {
            Statement::ExportDeclaration(export) => {
                matches!(
                    export.declaration,
                    Declaration::TSImportEqualsDeclaration(_)
                )
            }
            statement => matches!(statement, Statement::TSImportEqualsDeclaration(_)),
        };
        if alias {
            let statement = it.take_in(&self.b);
            let mut body = ArenaVec::new_in(&self.b);
            self.lower_statement(statement, None, &mut FxHashSet::default(), &mut body);
            *it = body
                .pop()
                .unwrap_or_else(|| Statement::new_empty_statement(SPAN, &self.b));
            debug_assert!(body.is_empty(), "an alias is written as one statement");
            return;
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

/// Whether `import` aliases a name, which has a value, rather than a module.
const fn aliases_name(import: &TSImportEqualsDeclaration<'_>) -> bool {
    !matches!(
        import.module_reference,
        TSModuleReference::ExternalModuleReference(_)
    )
}
