//! What a statement reads and writes as it runs.

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentExpression, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetProperty, CallExpression, Expression, ForOfStatement, ForStatementLeft,
    Function, IdentifierReference, ReturnStatement, SimpleAssignmentTarget, StaticBlock, TSType,
    UpdateExpression, VariableDeclarationKind,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::SymbolId;
use oxc_span::Span;
use oxc_syntax::scope::ScopeFlags;
use rsvelte_kernel::performance::stack::grow;
use rsvelte_svelte_semantic::resolve::Resolution;
use rustc_hash::FxHashSet;

use super::{Name, Names, is_primitive_const, name_of};

/// Meets every name that evaluating some code may read or run, the code inside its functions
/// included, through what each name was ever given.
struct Touch<'r, 'a, 'n> {
    res: &'r Resolution,
    names: &'n mut Names<'a>,
    seen: &'n mut FxHashSet<usize>,
}

impl<'r: 'a, 'a> Touch<'r, 'a, '_> {
    /// Whether the code at `address` is met for the first time.
    fn enter<T>(&mut self, node: &T) -> bool {
        self.seen.insert(std::ptr::from_ref(node).addr())
    }

    fn expression(&mut self, e: &Expression<'a>) {
        if self.enter(e) {
            grow(|| self.visit_expression(e));
        }
    }

    fn call(&mut self, call: &CallExpression<'a>) {
        if self.enter(call) {
            walk::walk_call_expression(self, call);
        }
    }

    /// What `symbol` was ever given: its declaration's value and each assignment's.
    fn values(&mut self, symbol: SymbolId) {
        let res = self.res;
        match res.declaration(symbol) {
            AstKind::VariableDeclarator(d) => {
                if let Some(init) = &d.init {
                    self.expression(init);
                }
            }
            AstKind::Function(f) if self.enter(f) => {
                grow(|| walk::walk_function(self, f, ScopeFlags::Function));
            }
            AstKind::Class(class) if self.enter(class) => {
                grow(|| walk::walk_class(self, class));
            }
            _ => {}
        }
        let (scoping, nodes) = (res.scoping(), res.semantic().nodes());
        for reference in scoping.get_resolved_references(symbol) {
            if !reference.is_write() {
                continue;
            }
            // An assignment in a default value of a pattern is nearer than the pattern's own.
            let written = nodes.ancestor_kinds(reference.node_id()).find(|kind| {
                matches!(
                    kind,
                    AstKind::AssignmentExpression(_)
                        | AstKind::UpdateExpression(_)
                        | AstKind::ForInStatement(_)
                        | AstKind::ForOfStatement(_)
                )
            });
            if let Some(AstKind::AssignmentExpression(assignment)) = written {
                self.expression(&assignment.right);
            }
        }
    }
}

impl<'r: 'a, 'a> Visit<'a> for Touch<'r, 'a, '_> {
    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        let res = self.res;
        let Some(name) = name_of(res, it) else {
            return;
        };
        self.names.insert(name);
        if let Name::Symbol(symbol) = name {
            // A function's own constant is made anew by each call.
            let scoping = res.scoping();
            let local = (scoping.scope_ancestors(scoping.symbol_scope_id(symbol)))
                .any(|scope| res.is_function_scope(scope));
            if local || !is_primitive_const(res, symbol) {
                self.values(symbol);
            }
        }
    }

    fn visit_ts_type(&mut self, _: &TSType<'a>) {}
}

/// Upstream `trace_references`: the names some code reads and those it may write as it runs,
/// outside the functions it only makes.
pub(super) struct Trace<'r, 'a> {
    res: &'r Resolution,
    pub(super) reads: Names<'a>,
    pub(super) writes: Names<'a>,
    reads_seen: FxHashSet<usize>,
    writes_seen: FxHashSet<usize>,
    /// Whether the code is the instance's own, outside any function.
    top: bool,
    /// The names of the `var`s a `for await` declares, which outlive its step.
    pub(super) escaped: Vec<(String, Span)>,
}

impl<'r: 'a, 'a> Trace<'r, 'a> {
    pub(super) fn new(res: &'r Resolution, top: bool) -> Self {
        Self {
            res,
            reads: Names::default(),
            writes: Names::default(),
            reads_seen: FxHashSet::default(),
            writes_seen: FxHashSet::default(),
            top,
            escaped: Vec::new(),
        }
    }

    pub(super) fn touch_read(&mut self, e: &Expression<'a>) {
        Touch {
            res: self.res,
            names: &mut self.reads,
            seen: &mut self.reads_seen,
        }
        .expression(e);
    }

    /// Writes the root of each target of the pattern, up to the first that names nothing.
    fn write_pattern(&mut self, target: &AssignmentTarget<'a>) -> bool {
        match target {
            AssignmentTarget::ArrayAssignmentTarget(pattern) => {
                (pattern.elements.iter())
                    .filter_map(|e| e.as_assignment_target_maybe_default())
                    .all(|e| self.write_maybe_default(e))
                    && pattern
                        .rest
                        .as_ref()
                        .is_none_or(|r| self.write_pattern(&r.target))
            }
            AssignmentTarget::ObjectAssignmentTarget(pattern) => {
                pattern.properties.iter().all(|property| match property {
                    AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(p) => {
                        self.write_name(&p.binding)
                    }
                    AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                        self.write_maybe_default(&p.binding)
                    }
                }) && pattern
                    .rest
                    .as_ref()
                    .is_none_or(|r| self.write_pattern(&r.target))
            }
            target => (target.as_simple_assignment_target())
                .and_then(written_root)
                .is_some_and(|root| self.write_name(root)),
        }
    }

    fn write_maybe_default(&mut self, target: &AssignmentTargetMaybeDefault<'a>) -> bool {
        match target {
            AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => {
                self.write_pattern(&d.binding)
            }
            target => (target.as_assignment_target()).is_some_and(|t| self.write_pattern(t)),
        }
    }

    fn write_name(&mut self, it: &IdentifierReference<'_>) -> bool {
        let name = match self.res.symbol(it) {
            Some(symbol) => Name::Symbol(symbol),
            None if self.res.is_store_subscription(&it.name) => {
                let Some(name) = self.res.unresolved_names().find(|n| *n == it.name.as_str())
                else {
                    return false;
                };
                Name::Store(name)
            }
            None => return false,
        };
        self.writes.insert(name);
        true
    }
}

/// The name whose value a write of `target` changes.
fn written_root<'t>(target: &'t SimpleAssignmentTarget<'t>) -> Option<&'t IdentifierReference<'t>> {
    use crate::lower::javascript::member_root;
    if let SimpleAssignmentTarget::AssignmentTargetIdentifier(name) = target {
        return Some(name);
    }
    target.as_member_expression().map_or_else(
        || target.get_expression().and_then(member_root),
        |member| member_root(member.object()),
    )
}

impl<'r: 'a, 'a> Visit<'a> for Trace<'r, 'a> {
    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}

    fn visit_ts_type(&mut self, _: &TSType<'a>) {}

    fn visit_static_block(&mut self, it: &StaticBlock<'a>) {
        let top = std::mem::replace(&mut self.top, false);
        walk::walk_static_block(self, it);
        self.top = top;
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        self.write_pattern(&it.left);
    }

    fn visit_update_expression(&mut self, it: &UpdateExpression<'a>) {
        if let Some(root) = written_root(&it.argument) {
            self.write_name(root);
        }
    }

    // Upstream takes a call to change whatever it can reach; an effect runs once every step has.
    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if self.res.rune_of_call(it) == Some("$effect") {
            return;
        }
        Touch {
            res: self.res,
            names: &mut self.writes,
            seen: &mut self.writes_seen,
        }
        .call(it);
    }

    // What a function returns may run at once, a function it returns included.
    fn visit_return_statement(&mut self, it: &ReturnStatement<'a>) {
        if let Some(argument) = &it.argument {
            self.touch_read(argument);
        }
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        if it.r#await {
            match &it.left {
                ForStatementLeft::VariableDeclaration(d) => {
                    if d.kind == VariableDeclarationKind::Var && self.top {
                        for id in d
                            .declarations
                            .iter()
                            .flat_map(|d| d.id.get_binding_identifiers())
                        {
                            self.escaped.push((id.name.to_string(), id.span));
                            if let Some(symbol) = id.symbol_id.get() {
                                self.writes.insert(Name::Symbol(symbol));
                            }
                        }
                    }
                }
                left => {
                    if let Some(target) = left.as_assignment_target() {
                        self.write_pattern(target);
                    }
                }
            }
        }
        walk::walk_for_of_statement(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        if let Some(name) = name_of(self.res, it) {
            self.reads.insert(name);
        }
    }
}
