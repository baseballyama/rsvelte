//! Which namespaces TypeScript's emit keeps, as its binder's `getModuleInstanceState` decides.
//!
//! It decides on the tree before anything is erased: a name an export list reexports is looked up
//! in the statement lists around it, so what it names must still be there.

use std::collections::{HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, Declaration, ExportDefaultDeclarationKind, ExportSpecifier, ModuleExportName,
    Program, Statement, TSNamespaceDeclaration, TSNamespaceDeclarationBody,
};
use oxc_ast_visit::Visit;
use oxc_span::{GetSpan, Span};

/// The namespaces TypeScript emits, and the statements in a namespace that make it emitted.
#[derive(Debug, Default)]
pub struct Instantiation {
    spans: HashSet<Span>,
}

impl Instantiation {
    #[must_use]
    pub fn new(program: &Program<'_>) -> Self {
        let mut resolver = Resolver::default();
        resolver.visit_program(program);
        Self {
            spans: resolver.recorded,
        }
    }

    /// Whether TypeScript emits `namespace`, which `declare` keeps it from outside a namespace.
    #[must_use]
    pub fn emits(&self, namespace: &TSNamespaceDeclaration<'_>) -> bool {
        self.spans.contains(&namespace.span)
    }

    /// Whether `statement` is a namespace TypeScript emits, or a statement of a namespace's body
    /// that makes TypeScript emit it.
    #[must_use]
    pub fn instantiates(&self, statement: &Statement<'_>) -> bool {
        self.spans.contains(&statement.span())
    }
}

#[derive(Default)]
struct Resolver<'a> {
    /// Each statement's state by address; `None` while it is computed, which a cycle reads as not
    /// instantiated, as TypeScript's `visited` map does.
    states: HashMap<usize, Option<bool>>,
    recorded: HashSet<Span>,
    /// The statement lists around what is visited that a name is looked up in: the file's, and
    /// each namespace body's and block's.
    scopes: Vec<&'a [Statement<'a>]>,
}

type Scopes<'s, 'a> = [&'s [Statement<'a>]];

impl<'a> Visit<'a> for Resolver<'a> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let (list, members) = match kind {
            AstKind::Program(program) => (&program.body, false),
            AstKind::TSModuleBlock(block) => (&block.body, true),
            AstKind::BlockStatement(block) => (&block.body, false),
            AstKind::FunctionBody(body) => (&body.statements, false),
            AstKind::StaticBlock(block) => (&block.body, false),
            AstKind::SwitchCase(case) => {
                self.record(&case.consequent, false);
                return;
            }
            // A namespace that is a statement's body, as in `if (a) namespace N {}`.
            kind => {
                for body in statement_bodies(kind).into_iter().flatten() {
                    self.record(std::slice::from_ref(body), false);
                }
                return;
            }
        };
        self.scopes.push(list);
        self.record(list, members);
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        if matches!(
            kind,
            AstKind::Program(_)
                | AstKind::TSModuleBlock(_)
                | AstKind::BlockStatement(_)
                | AstKind::FunctionBody(_)
                | AstKind::StaticBlock(_)
        ) {
            self.scopes.pop();
        }
    }
}

impl<'a> Resolver<'a> {
    /// Records what in `list` instantiates: every statement when `members` (`list` is a
    /// namespace's body), otherwise only a namespace or a `global` block that no `declare` makes
    /// ambient.
    fn record(&mut self, list: &'a [Statement<'a>], members: bool) {
        let scopes = std::mem::take(&mut self.scopes);
        for statement in list {
            let namespace = namespace(statement);
            let global = matches!(statement, Statement::TSGlobalDeclaration(g) if !g.declare);
            if !(members || global || namespace.is_some_and(|n| !n.declare)) {
                continue;
            }
            // Each decision starts from an empty map, so a state settled inside another
            // statement's unfinished cycle is not reused.
            self.states.clear();
            if self.state(statement, &scopes) {
                self.recorded.insert(statement.span());
                let mut inner = namespace;
                while let Some(n) = inner {
                    self.recorded.insert(n.span);
                    inner = match &n.body {
                        TSNamespaceDeclarationBody::TSNamespaceDeclaration(n) => Some(n),
                        TSNamespaceDeclarationBody::TSModuleBlock(_) => None,
                    };
                }
            }
        }
        self.scopes = scopes;
    }
}

impl Resolver<'_> {
    /// `getModuleInstanceStateCached`: whether `statement`, the last list of `scopes` holding it,
    /// makes the namespace around it instantiated, a const enum included.
    fn state<'s, 'a>(&mut self, statement: &'s Statement<'a>, scopes: &Scopes<'s, 'a>) -> bool {
        let key = std::ptr::from_ref(statement) as usize;
        if let Some(state) = self.states.get(&key) {
            return state.unwrap_or(false);
        }
        self.states.insert(key, None);
        let state = self.worker(statement, scopes);
        self.states.insert(key, Some(state));
        state
    }

    /// `getModuleInstanceStateWorker`.
    fn worker<'s, 'a>(&mut self, statement: &'s Statement<'a>, scopes: &Scopes<'s, 'a>) -> bool {
        match statement {
            Statement::ImportDeclaration(_) => false,
            Statement::ExportNamedDeclaration(list) => {
                (list.specifiers.iter()).any(|specifier| self.alias_target(specifier, scopes))
            }
            Statement::ExportDefaultDeclaration(export) => !matches!(
                export.declaration,
                ExportDefaultDeclarationKind::TSInterfaceDeclaration(_)
            ),
            Statement::ExportDeclaration(export) => {
                self.declaration(&export.declaration, scopes, true)
            }
            statement => statement
                .as_declaration()
                .is_none_or(|declaration| self.declaration(declaration, scopes, false)),
        }
    }

    fn declaration<'s, 'a>(
        &mut self,
        declaration: &'s Declaration<'a>,
        scopes: &Scopes<'s, 'a>,
        exported: bool,
    ) -> bool {
        match declaration {
            Declaration::TSInterfaceDeclaration(_) | Declaration::TSTypeAliasDeclaration(_) => {
                false
            }
            Declaration::TSImportEqualsDeclaration(_) => exported,
            Declaration::TSNamespaceDeclaration(n) => self.block(body(n), scopes),
            Declaration::TSExternalModuleDeclaration(m) => {
                (m.body.as_ref()).is_none_or(|block| self.block(&block.body, scopes))
            }
            Declaration::TSGlobalDeclaration(g) => self.block(&g.body.body, scopes),
            _ => true,
        }
    }

    fn block<'s, 'a>(&mut self, body: &'s [Statement<'a>], outer: &Scopes<'s, 'a>) -> bool {
        let scopes = [outer, &[body]].concat();
        body.iter().any(|statement| self.state(statement, &scopes))
    }

    /// `getModuleInstanceStateForAliasTarget`: the nearest list declaring the name decides, and a
    /// name no list declares may be a value.
    fn alias_target<'a>(
        &mut self,
        specifier: &ExportSpecifier<'a>,
        scopes: &Scopes<'_, 'a>,
    ) -> bool {
        let ModuleExportName::IdentifierReference(local) = &specifier.local else {
            return true;
        };
        for depth in (0..scopes.len()).rev() {
            let mut found = false;
            for statement in scopes[depth] {
                if declares(statement, &local.name) {
                    // An import alias is ambiguous, so its re-export counts as a value.
                    if self.state(statement, &scopes[..=depth])
                        || matches!(statement, Statement::TSImportEqualsDeclaration(_))
                    {
                        return true;
                    }
                    found = true;
                }
            }
            if found {
                return false;
            }
        }
        true
    }
}

/// The statements `kind` has as bodies, not in a list.
const fn statement_bodies(kind: AstKind<'_>) -> [Option<&Statement<'_>>; 2] {
    match kind {
        AstKind::IfStatement(it) => [Some(&it.consequent), it.alternate.as_ref()],
        AstKind::LabeledStatement(it) => [Some(&it.body), None],
        AstKind::WhileStatement(it) => [Some(&it.body), None],
        AstKind::DoWhileStatement(it) => [Some(&it.body), None],
        AstKind::ForStatement(it) => [Some(&it.body), None],
        AstKind::ForInStatement(it) => [Some(&it.body), None],
        AstKind::ForOfStatement(it) => [Some(&it.body), None],
        AstKind::WithStatement(it) => [Some(&it.body), None],
        _ => [None, None],
    }
}

/// The namespace `statement` declares, exported or not.
fn namespace<'s, 'a>(statement: &'s Statement<'a>) -> Option<&'s TSNamespaceDeclaration<'a>> {
    match statement {
        Statement::TSNamespaceDeclaration(n) => Some(n),
        Statement::ExportDeclaration(export) => match &export.declaration {
            Declaration::TSNamespaceDeclaration(n) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

/// The statements of `namespace`, through the namespaces a dotted name nests.
fn body<'s, 'a>(namespace: &'s TSNamespaceDeclaration<'a>) -> &'s [Statement<'a>] {
    match &namespace.body {
        TSNamespaceDeclarationBody::TSModuleBlock(block) => &block.body,
        TSNamespaceDeclarationBody::TSNamespaceDeclaration(inner) => body(inner),
    }
}

/// TypeScript's `nodeHasName`: a declaration named `name` by an identifier, which a destructured
/// variable is not.
fn declares(statement: &Statement<'_>, name: &str) -> bool {
    let declaration = match statement {
        Statement::TSNamespaceExportDeclaration(export) => return export.id.name == name,
        Statement::ExportDeclaration(export) => &export.declaration,
        Statement::ExportDefaultDeclaration(export) => {
            let id = match &export.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(f) => f.id.as_ref(),
                ExportDefaultDeclarationKind::ClassDeclaration(c) => c.id.as_ref(),
                ExportDefaultDeclarationKind::TSInterfaceDeclaration(i) => Some(&i.id),
                _ => None,
            };
            return id.is_some_and(|id| id.name == name);
        }
        statement => match statement.as_declaration() {
            Some(declaration) => declaration,
            None => return false,
        },
    };
    match declaration {
        Declaration::VariableDeclaration(variables) => variables
            .declarations
            .iter()
            .any(|d| matches!(&d.id, BindingPattern::BindingIdentifier(id) if id.name == name)),
        Declaration::TSGlobalDeclaration(_) => name == "global",
        declaration => declaration.id().is_some_and(|id| id.name == name),
    }
}
