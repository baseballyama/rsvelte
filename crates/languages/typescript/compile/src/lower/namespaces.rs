//! A namespace's body as the function TypeScript runs it in, with what it exports assigned to the
//! function's parameter.

use oxc_allocator::{ArenaBox, ArenaVec, TakeIn};
use oxc_ast::ast::{
    Declaration, Expression, FunctionBody, Statement, TSModuleReference, TSNamespaceDeclaration,
    TSNamespaceDeclarationBody, TSTypeName, VariableDeclarationKind, VariableDeclarator,
};
use oxc_ast_visit::VisitMut;
use oxc_span::Span;
use oxc_syntax::scope::ScopeFlags;
use rustc_hash::FxHashSet;

use super::{Container, Export, Lowering};

pub(super) mod indexed;

impl<'a> Lowering<'a> {
    pub(super) fn lower_namespace(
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
        let body_span = match &namespace.body {
            TSNamespaceDeclarationBody::TSModuleBlock(block) => block.span,
            TSNamespaceDeclarationBody::TSNamespaceDeclaration(inner) => inner.span,
        };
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
                FunctionBody::boxed(body_span, block.directives, block.body, &self.b)
            }
            // The inner names of `namespace A.B` are declared as the outer one is.
            TSNamespaceDeclarationBody::TSNamespaceDeclaration(inner) => {
                let mut statements = ArenaVec::new_in(&self.b);
                let mut inner_declared = FxHashSet::default();
                let at = (inner.span, Export::Namespace(parameter));
                self.lower_namespace(inner, at, &mut inner_declared, &mut statements);
                FunctionBody::boxed(body_span, [], statements, &self.b)
            }
        };
        self.containers.pop();
        out.push(self.call_with_object(name, parameter, at, (body, scope)));
    }

    /// `declaration`, exported from the namespace whose parameter is `parameter`.
    pub(super) fn export_member(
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
                // Whether `assignments` holds a plain declarator's, which a pattern after it
                // may read through the object.
                let mut plain = false;
                for mut declarator in variables.declarations.take_in(&self.b) {
                    let Some(mut init) = declarator.init.take() else {
                        continue;
                    };
                    self.visit_expression(&mut init);
                    if let Some(name) = declarator.id.get_binding_identifier() {
                        let target = self.b.member(self.b.id(parameter), &name.name);
                        assignments.push(self.b.assign_member(target, init));
                        plain = true;
                        continue;
                    }
                    if std::mem::take(&mut plain) {
                        let at = (variables.span, span, variables.kind);
                        self.flush_export(at, &mut kept, &mut assignments, out);
                    }
                    let bound = declarator.id.get_binding_identifiers();
                    self.bound.extend(
                        bound
                            .iter()
                            .filter_map(|id| Some((id.symbol_id.get()?, id.span.end))),
                    );
                    // Its defaults and computed keys read what the namespace exports too.
                    self.visit_binding_pattern(&mut declarator.id);
                    for name in declarator.id.get_binding_identifiers() {
                        let target = self.b.member(self.b.id(parameter), &name.name);
                        let value = self.b.id(&name.name);
                        assignments.push(self.b.assign_member(target, value));
                    }
                    declarator.type_annotation = None;
                    if indexed::holds_array(&declarator.id)
                        && indexed::reads_in_order(&declarator.id)
                    {
                        let id = declarator.id.take_in(&self.b);
                        self.indexed_declarators(id, init, &mut kept);
                    } else {
                        declarator.init = Some(init);
                        kept.push(declarator);
                    }
                }
                self.bound.clear();
                let at = (variables.span, span, variables.kind);
                self.flush_export(at, &mut kept, &mut assignments, out);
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

    /// Declares `kept` as the declaration at `declared` does, then assigns `assignments` at the
    /// export's span.
    fn flush_export(
        &self,
        (declared, span, kind): (Span, Span, VariableDeclarationKind),
        kept: &mut Vec<VariableDeclarator<'a>>,
        assignments: &mut Vec<Expression<'a>>,
        out: &mut ArenaVec<'a, Statement<'a>>,
    ) {
        if !kept.is_empty() {
            let declarators = self.b.vec(kept.drain(..));
            let declaration =
                Declaration::new_variable_declaration(declared, kind, declarators, false, &self.b);
            out.push(Statement::from(declaration));
        }
        if !assignments.is_empty() {
            // At the declaration's span, so its comments print before it as TypeScript's
            // `setTextRange` keeps them.
            let assignments = self.b.comma_list(std::mem::take(assignments));
            out.push(Statement::new_expression_statement(
                span,
                assignments,
                &self.b,
            ));
        }
    }

    pub(super) fn member_assignment(&self, parameter: &str, name: &str) -> Statement<'a> {
        let target = self.b.member(self.b.id(parameter), name);
        self.b
            .statement(self.b.assign_member(target, self.b.id(name)))
    }

    /// What `import A = B.C` gives `A`; nothing for a type or for `require`, which an ES module
    /// does not have.
    pub(super) fn alias_value(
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
            TSModuleReference::QualifiedName(name) => {
                self.b.entity(TSTypeName::QualifiedName(name))
            }
        };
        self.visit_expression(&mut value);
        Some(value)
    }
}
