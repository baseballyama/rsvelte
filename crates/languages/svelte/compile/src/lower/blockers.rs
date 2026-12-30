//! Upstream `calculate_blockers`: the top-level `await`s of an instance script split it into
//! steps, and each name a later step declares or may write waits for that step's promise.

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionBody, ArrowFunctionExpression, BindingIdentifier, Class, Declaration, Expression,
    Function, IdentifierReference, Program, Statement, VariableDeclarationKind, VariableDeclarator,
};
use oxc_ast_visit::Visit;
use oxc_semantic::SymbolId;
use oxc_span::{GetSpan, Span};
use rsvelte_svelte_semantic::resolve::{Resolution, is_derived_rune};
use rsvelte_svelte_semantic::typescript::without_typescript;
use rsvelte_typescript_compile::strip::is_type_only;
use rustc_hash::{FxHashMap, FxHashSet};

mod dependencies;
mod trace;

use dependencies::{Dependencies, Node};
use trace::Trace;

use super::async_arrow::{declarator_awaits, is_primitive, statement_awaits};

/// The promise a name's value waits for: one step of the instance script, or of a fragment's
/// declarations.
///
/// Upstream makes a new expression for each statement it traces and tells blockers apart by it,
/// so two statements of one step give two blockers that print alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Blocker {
    /// The list of promises: the instance's, or a fragment's.
    pub(super) run: Run,
    pub(super) step: u32,
    statement: u32,
}

/// A list of promises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Run {
    /// `$$promises`.
    Instance,
    /// A fragment's, numbered in the order upstream names them.
    Fragment(u32),
}

impl Blocker {
    /// The blocker of the declaration that runs as `step` of a fragment.
    pub(super) const fn of_fragment(fragment: u32, step: u32) -> Self {
        Self {
            run: Run::Fragment(fragment),
            step,
            statement: step,
        }
    }
}

/// What each name waits for, and how the instance script runs.
#[derive(Debug, Default)]
pub(crate) struct InstanceBody {
    pub(super) symbols: FxHashMap<SymbolId, Blocker>,
    /// The store subscriptions (`$name`) that wait.
    pub(super) stores: FxHashMap<String, Blocker>,
    /// Whether each step awaits.
    pub(super) steps: Vec<bool>,
    /// The step of each statement and declarator that runs in one, by where it starts.
    pub(super) step_of: FxHashMap<u32, u32>,
    /// The names the steps assign, which the component declares before them.
    pub(super) hoisted: Vec<(String, Span)>,
}

/// A name of upstream's scopes: a binding, or a store subscription.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Name<'a> {
    Symbol(SymbolId),
    Store(&'a str),
}

/// The names met, each once, in the order they are met.
#[derive(Default)]
struct Names<'a> {
    known: FxHashSet<Name<'a>>,
    ordered: Vec<Name<'a>>,
}

impl<'a> Names<'a> {
    fn insert(&mut self, name: Name<'a>) {
        if self.known.insert(name) {
            self.ordered.push(name);
        }
    }
}

/// Upstream `is_primitive_const`: nothing can change what the name holds.
fn is_primitive_const(res: &Resolution, symbol: SymbolId) -> bool {
    res.variable_kind(symbol) == Some(VariableDeclarationKind::Const)
        && matches!(res.declaration(symbol), AstKind::VariableDeclarator(d)
            if d.id.is_binding_identifier() && d.init.as_ref().is_some_and(is_primitive))
}

fn name_of<'a>(res: &Resolution, it: &IdentifierReference<'a>) -> Option<Name<'a>> {
    res.symbol(it)
        .map(Name::Symbol)
        .or_else(|| (res.is_store_subscription(&it.name)).then(|| Name::Store(it.name.as_str())))
}

/// A function or a derived, which may read names declared after it.
struct Deferred<'a> {
    ids: Vec<&'a BindingIdentifier<'a>>,
    value: DeferredValue<'a>,
}

enum DeferredValue<'a> {
    Function(&'a Function<'a>),
    Arrow(&'a ArrowFunctionExpression<'a>),
    Derived(&'a VariableDeclarator<'a>),
}

/// Walks the instance script's statements and gives each step its number.
struct Scan<'r, 'a> {
    res: &'r Resolution,
    typescript: bool,
    body: InstanceBody,
    blockers: FxHashMap<Name<'a>, Blocker>,
    awaited: bool,
    /// Whether the last step takes more statements that do not await.
    open: bool,
    statements: u32,
    deferred: Vec<Deferred<'a>>,
}

impl<'r: 'a, 'a> Scan<'r, 'a> {
    fn statement(&mut self, statement: &'a Statement<'a>) {
        if is_type_only(statement) {
            // Upstream leaves an empty statement where it erases a type, and that takes a step.
            if self.typescript {
                self.other(statement.span(), false, None, |_| {});
            }
            return;
        }
        match statement {
            Statement::ImportDeclaration(_)
            | Statement::ExportDefaultDeclaration(_)
            | Statement::ExportAllDeclaration(_)
            | Statement::ExportNamedDeclaration(_)
            | Statement::ExportFromDeclaration(_) => {}
            Statement::ExportDeclaration(export) => match &export.declaration {
                Declaration::VariableDeclaration(d) => {
                    d.declarations.iter().for_each(|d| self.declarator(d));
                }
                Declaration::FunctionDeclaration(f) => self.function(f),
                declaration => {
                    let class = match declaration {
                        Declaration::ClassDeclaration(class) => Some(&**class),
                        _ => None,
                    };
                    let mut awaits = super::async_arrow::Awaits::default();
                    awaits.visit_declaration(declaration);
                    self.other(statement.span(), awaits.found(), class, |t| {
                        t.visit_declaration(declaration);
                    });
                }
            },
            Statement::VariableDeclaration(d) => {
                d.declarations.iter().for_each(|d| self.declarator(d));
            }
            Statement::FunctionDeclaration(f) => self.function(f),
            _ => {
                let class = match statement {
                    Statement::ClassDeclaration(class) => Some(&**class),
                    _ => None,
                };
                let awaits = statement_awaits(statement);
                self.other(statement.span(), awaits, class, |t| {
                    t.visit_statement(statement);
                });
            }
        }
    }

    fn function(&mut self, f: &'a Function<'a>) {
        self.deferred.push(Deferred {
            ids: f.id.iter().collect(),
            value: DeferredValue::Function(f),
        });
    }

    fn declarator(&mut self, d: &'a VariableDeclarator<'a>) {
        let init = d.init.as_ref().map(without_typescript);
        let rune = init
            .and_then(|init| self.res.rune(init))
            .map(|(rune, _)| rune);
        if rune == Some("$props.id") {
            return;
        }
        let awaits = declarator_awaits(d);
        self.awaited |= awaits;
        let function = match init {
            Some(Expression::ArrowFunctionExpression(arrow)) => Some(DeferredValue::Arrow(arrow)),
            Some(Expression::FunctionExpression(f)) => Some(DeferredValue::Function(f)),
            _ => None,
        };
        let is_function = function.is_some();
        let value = function.or_else(|| {
            (!awaits && rune.is_some_and(is_derived_rune)).then_some(DeferredValue::Derived(d))
        });
        if let Some(value) = value {
            self.deferred.push(Deferred {
                ids: d.id.get_binding_identifiers(),
                value,
            });
        }
        if !is_function && self.awaited {
            self.step(d.span, awaits, &d.id.get_binding_identifiers(), |t| {
                t.visit_variable_declarator(d);
            });
        }
    }

    fn other(
        &mut self,
        span: Span,
        awaits: bool,
        class: Option<&'a Class<'a>>,
        trace: impl FnOnce(&mut Trace<'r, 'a>),
    ) {
        self.awaited |= awaits;
        if self.awaited {
            let ids: Vec<_> = class.and_then(|c| c.id.as_ref()).into_iter().collect();
            self.step(span, awaits, &ids, trace);
        }
    }

    /// Upstream `add_async_node`: a step of its own for what awaits, one shared with its
    /// neighbours for what does not.
    fn step(
        &mut self,
        span: Span,
        awaits: bool,
        declared: &[&'a BindingIdentifier<'a>],
        trace: impl FnOnce(&mut Trace<'r, 'a>),
    ) {
        let mut found = Trace::new(self.res, true);
        trace(&mut found);
        self.body.hoisted.append(&mut found.escaped);
        if awaits || !self.open {
            self.body.steps.push(awaits);
        }
        self.open = !awaits;
        let step = (self.body.steps.len() - 1) as u32;
        let blocker = Blocker {
            run: Run::Instance,
            step,
            statement: self.statements,
        };
        self.statements += 1;
        for name in found.writes.ordered {
            // A call that is given a constant primitive cannot change it.
            if !matches!(name, Name::Symbol(symbol) if is_primitive_const(self.res, symbol)) {
                self.blockers.insert(name, blocker);
            }
        }
        for id in declared {
            self.body.hoisted.push((id.name.to_string(), id.span));
            if let Some(symbol) = id.symbol_id.get() {
                self.blockers.insert(Name::Symbol(symbol), blocker);
            }
        }
        self.body.step_of.insert(span.start, step);
    }

    /// Gives each function, derived and store subscription the last step it depends on.
    fn propagate(&mut self, stores: &'a [String]) {
        let (res, deferred) = (self.res, std::mem::take(&mut self.deferred));
        let names = (deferred.iter().flat_map(|d| &d.ids))
            .filter_map(|id| id.symbol_id.get())
            .map(Name::Symbol)
            .chain(stores.iter().map(|name| Name::Store(name)));
        let values = (0..deferred.len()).map(Node::Value);
        let mut dependencies = Dependencies::new(
            std::mem::take(&mut self.blockers),
            names.map(Node::Name).chain(values),
        );
        for name in stores {
            let store = (res.scoping()).find_binding(res.instance_scope(), name[1..].into());
            if let Some(store) = store {
                let subscription = Node::Name(Name::Store(name));
                dependencies.add(subscription, Node::Name(Name::Symbol(store)));
            }
        }
        for (i, d) in deferred.iter().enumerate() {
            let value = Node::Value(i);
            for name in dependencies_of(res, &d.value) {
                dependencies.add(value, Node::Name(name));
            }
            for symbol in d.ids.iter().filter_map(|id| id.symbol_id.get()) {
                dependencies.add(Node::Name(Name::Symbol(symbol)), value);
            }
        }
        #[expect(clippy::iter_over_hash_type, reason = "each goes to a map of its own")]
        for (node, blocker) in dependencies.settle() {
            match node {
                Node::Name(Name::Symbol(symbol)) => _ = self.body.symbols.insert(symbol, blocker),
                Node::Name(Name::Store(name)) => {
                    self.body.stores.insert(name.to_owned(), blocker);
                }
                Node::Value(_) => {}
            }
        }
    }
}

/// The names a function's body or a derived reads or writes.
fn dependencies_of<'r: 'a, 'a>(res: &'r Resolution, value: &DeferredValue<'a>) -> Vec<Name<'a>> {
    let mut trace = Trace::new(res, false);
    match value {
        DeferredValue::Function(f) => {
            if let Some(body) = &f.body {
                trace.visit_function_body(body);
            }
        }
        DeferredValue::Arrow(arrow) => match &arrow.body {
            ArrowFunctionBody::FunctionBody(body) => trace.visit_function_body(body),
            // A concise body is an implicit `return`.
            body => {
                if let Some(e) = body.as_expression() {
                    trace.touch_read(e);
                }
            }
        },
        DeferredValue::Derived(d) => trace.visit_variable_declarator(d),
    }
    let mut names = trace.reads.ordered;
    names.extend(trace.writes.ordered);
    names
}
/// How the instance script `program` runs, whose component reads the stores `stores`; nothing
/// waits when it has no top-level `await`.
pub(super) fn instance_body<'a>(
    program: &'a Program<'a>,
    res: &'a Resolution,
    stores: &'a [String],
) -> InstanceBody {
    let mut scan = Scan {
        res,
        typescript: program.source_type.is_typescript(),
        body: InstanceBody::default(),
        blockers: FxHashMap::default(),
        awaited: false,
        open: false,
        statements: 0,
        deferred: Vec::new(),
    };
    for statement in &program.body {
        scan.statement(statement);
    }
    if scan.awaited {
        scan.propagate(stores);
    }
    scan.body
}
