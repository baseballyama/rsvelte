//! Upstream `async_arrow`: an async function in which the code after an `await` still finds the
//! component, the effect and the rendering context it started in.
//!
//! An `await` followed by code that may read the context restores it with
//! `(await $.save(…))()`, and the function then ends with `$.unsave()`.

use oxc_allocator::{ArenaBox, TakeIn};
use oxc_ast::ast::{
    Argument, ArrowFunctionBody, ArrowFunctionExpression, AssignmentExpression, AssignmentTarget,
    AssignmentTargetPropertyProperty, AwaitExpression, BinaryExpression, BinaryOperator,
    BindingPattern, BindingProperty, BlockStatement, CallExpression, Class, ClassBody,
    ClassElement, ClassType, ConditionalExpression, DoWhileStatement, Expression, ForInStatement,
    ForOfStatement, ForStatement, FormalParameters, Function, ImportExpression, MemberExpression,
    NewExpression, ObjectMethodProperty, ObjectProperty, PropertyKey, SpreadElement, Statement,
    TaggedTemplateExpression, TemplateLiteral, UnaryExpression, UnaryOperator, UpdateExpression,
    VariableDeclarator, WhileStatement,
};
use oxc_ast_visit::{Visit, VisitMut, walk, walk_mut};
use oxc_span::SPAN;
use oxc_syntax::operator::AssignmentOperator;
use oxc_syntax::scope::ScopeFlags;
use rustc_hash::FxHashSet;

use super::Builder;
use super::builder::Runtime;

/// What an async function evaluates.
pub(super) enum Body<'o> {
    Expression(Expression<'o>),
    Block(Vec<Statement<'o>>),
}

impl Body<'_> {
    /// Whether it awaits, outside any function in it.
    pub(super) fn awaits(&self) -> bool {
        match self {
            Self::Expression(e) => awaits(e),
            Self::Block(statements) => statements.iter().any(statement_awaits),
        }
    }
}

/// The async arrow function of `parameters` and `body`.
pub(super) fn async_arrow<'o>(
    b: &Builder<'o>,
    parameters: ArenaBox<'o, FormalParameters<'o>>,
    body: Body<'o>,
) -> Expression<'o> {
    let mut found = Suspensions::default();
    match &body {
        Body::Expression(e) => found.visit_expression(e),
        Body::Block(statements) => statements.iter().for_each(|s| found.visit_statement(s)),
    }
    let Suspensions {
        saved,
        for_await: loops,
        ..
    } = found;
    if saved.is_empty() && !loops {
        return match body {
            Body::Expression(e) => async_expression(b, parameters, e),
            Body::Block(statements) => b.arrow_block(parameters, statements, true),
        };
    }
    let mut save = Save { b, saved: &saved };
    let mut statements = match body {
        Body::Expression(mut e) => {
            save.visit_expression(&mut e);
            vec![b.return_(Some(e))]
        }
        // The body of a loop that is the whole function cleans up after itself.
        Body::Block(mut statements) => {
            if let [Statement::ForOfStatement(only)] = statements.as_mut_slice()
                && only.r#await
            {
                save.for_await(only);
                if saved.is_empty() {
                    statements.insert(0, save_context(b));
                    return b.arrow_block(parameters, statements, true);
                }
            } else {
                for statement in &mut statements {
                    save.visit_statement(statement);
                }
            }
            statements
        }
    };
    statements = vec![try_finally(b, statements, b.member(b.id("$"), "unsave"))];
    if loops {
        statements.insert(0, save_context(b));
    }
    b.arrow_block(parameters, statements, true)
}

/// `async () => e`, or `() => e.argument` where `e` awaits nothing else.
fn async_expression<'o>(
    b: &Builder<'o>,
    parameters: ArenaBox<'o, FormalParameters<'o>>,
    e: Expression<'o>,
) -> Expression<'o> {
    match e {
        Expression::AwaitExpression(awaited) if !awaits(&awaited.argument) => {
            b.arrow(parameters, awaited.unbox().argument)
        }
        e => Expression::new_arrow_function_expression(
            SPAN,
            true,
            None,
            parameters,
            None,
            ArrowFunctionBody::from(e),
            b,
        ),
    }
}

/// Upstream `has_await_expression`: whether evaluating `e` awaits, outside any function in it.
pub(super) fn awaits(e: &Expression<'_>) -> bool {
    let mut found = Awaits::default();
    found.visit_expression(e);
    found.0
}

/// [`awaits`] of a function of a `bind:` pair, whose body upstream takes for the expression.
pub(super) fn accessor_awaits(e: &Expression<'_>) -> bool {
    let Expression::ArrowFunctionExpression(arrow) = e.get_inner_expression() else {
        return awaits(e);
    };
    let mut found = Awaits::default();
    found.visit_arrow_function_body(&arrow.body);
    found.0
}

/// [`awaits`] of a statement.
pub(super) fn statement_awaits(statement: &Statement<'_>) -> bool {
    let mut found = Awaits::default();
    found.visit_statement(statement);
    found.0
}

/// [`awaits`] of a pattern a declaration or a block binds.
pub(super) fn pattern_awaits(pattern: &BindingPattern<'_>) -> bool {
    let mut found = Awaits::default();
    found.visit_binding_pattern(pattern);
    found.0
}

/// [`awaits`] of a declarator, its pattern included.
pub(super) fn declarator_awaits(declarator: &VariableDeclarator<'_>) -> bool {
    let mut found = Awaits::default();
    found.visit_variable_declarator(declarator);
    found.0
}

/// Finds an `await` or a `for await` outside any function.
#[derive(Default)]
pub(super) struct Awaits(bool);

impl Awaits {
    pub(super) const fn found(&self) -> bool {
        self.0
    }
}

impl<'a> Visit<'a> for Awaits {
    fn visit_expression(&mut self, it: &Expression<'a>) {
        if !self.0 {
            walk::walk_expression(self, it);
        }
    }

    fn visit_await_expression(&mut self, _: &AwaitExpression<'a>) {
        self.0 = true;
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        if it.r#await {
            self.0 = true;
        } else {
            walk::walk_for_of_statement(self, it);
        }
    }

    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}
}

/// `const $$restore = $.save_context();`
fn save_context<'o>(b: &Builder<'o>) -> Statement<'o> {
    b.const_("$$restore", b.runtime("save_context", []))
}

fn try_finally<'o>(
    b: &Builder<'o>,
    statements: impl IntoIterator<Item = Statement<'o>>,
    cleanup: Expression<'o>,
) -> Statement<'o> {
    let cleanup = b.statement(b.call(cleanup, []));
    let block = BlockStatement::boxed(SPAN, b.vec(statements), b);
    let finalizer = BlockStatement::boxed(SPAN, b.vec([cleanup]), b);
    Statement::new_try_statement(SPAN, block, None, Some(finalizer), b)
}

/// The address of an `await`, which its box keeps while the tree around it moves.
fn address(awaited: &AwaitExpression<'_>) -> usize {
    std::ptr::from_ref(awaited).addr()
}

/// Upstream's `is_primitive`: `e` evaluates to a primitive value, so that coercing it runs no code.
pub(super) fn is_primitive(e: &Expression<'_>) -> bool {
    match e.get_inner_expression() {
        Expression::StringLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::UnaryExpression(_)
        | Expression::BinaryExpression(_)
        | Expression::TemplateLiteral(_)
        | Expression::UpdateExpression(_) => true,
        Expression::AwaitExpression(e) => is_primitive(&e.argument),
        Expression::ConditionalExpression(e) => {
            is_primitive(&e.consequent) && is_primitive(&e.alternate)
        }
        Expression::LogicalExpression(e) => is_primitive(&e.left) && is_primitive(&e.right),
        Expression::SequenceExpression(e) => e.expressions.last().is_some_and(is_primitive),
        _ => false,
    }
}

/// The `await`s of one function that restore the context, found in the order they are evaluated.
#[derive(Default)]
struct Suspensions {
    saved: FxHashSet<usize>,
    /// The `await`s on this path that nothing has needed the context after yet.
    pending: FxHashSet<usize>,
    /// Whether an `await` on this path has restored the context, which each later one must.
    restored: bool,
    /// Whether a later iteration may run code after an `await` met here.
    in_loop: bool,
    for_await: bool,
}

impl Suspensions {
    /// The code met here may read the context.
    fn reads_context(&mut self) {
        if !self.pending.is_empty() {
            self.saved.extend(self.pending.drain());
            self.restored = true;
        }
    }

    fn within_loop(&mut self, walk: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.in_loop, true);
        walk(self);
        self.in_loop = outer;
    }

    /// A computed key is evaluated and coerced to name its property.
    fn key(&mut self, key: &PropertyKey<'_>) {
        if !key.is_computed() {
            return;
        }
        self.visit_property_key(key);
        if !key.as_expression().is_some_and(is_primitive) {
            self.reads_context();
        }
    }
}

impl<'a> Visit<'a> for Suspensions {
    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}

    fn visit_await_expression(&mut self, it: &AwaitExpression<'a>) {
        walk::walk_await_expression(self, it);
        // An `await` reads `then` of its argument, which may read the context.
        self.reads_context();
        if self.restored || self.in_loop {
            self.saved.insert(address(it));
            self.restored = true;
        } else {
            self.pending.insert(address(it));
        }
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if is_context_free(it) {
            self.visit_arguments(&it.arguments);
        } else {
            walk::walk_call_expression(self, it);
            self.reads_context();
        }
    }

    fn visit_binary_expression(&mut self, it: &BinaryExpression<'a>) {
        walk::walk_binary_expression(self, it);
        let coerces = !matches!(
            it.operator,
            BinaryOperator::StrictEquality | BinaryOperator::StrictInequality
        );
        if coerces && (!is_primitive(&it.left) || !is_primitive(&it.right)) {
            self.reads_context();
        }
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        for e in &it.expressions {
            self.visit_expression(e);
            if !is_primitive(e) {
                self.reads_context();
            }
        }
    }

    fn visit_unary_expression(&mut self, it: &UnaryExpression<'a>) {
        walk::walk_unary_expression(self, it);
        let coerces = matches!(
            it.operator,
            UnaryOperator::UnaryPlus | UnaryOperator::UnaryNegation | UnaryOperator::BitwiseNot
        );
        if it.operator == UnaryOperator::Delete || (coerces && !is_primitive(&it.argument)) {
            self.reads_context();
        }
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        match &it.left {
            AssignmentTarget::AssignmentTargetIdentifier(_) => {
                self.visit_expression(&it.right);
                if !matches!(
                    it.operator,
                    AssignmentOperator::Assign
                        | AssignmentOperator::LogicalAnd
                        | AssignmentOperator::LogicalOr
                        | AssignmentOperator::LogicalNullish
                ) {
                    self.reads_context();
                }
                return;
            }
            // The value is evaluated before the pattern's defaults and computed keys.
            AssignmentTarget::ArrayAssignmentTarget(_)
            | AssignmentTarget::ObjectAssignmentTarget(_) => {
                self.visit_expression(&it.right);
                self.visit_assignment_target(&it.left);
            }
            _ => {
                self.visit_assignment_target(&it.left);
                self.visit_expression(&it.right);
            }
        }
        self.reads_context();
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        self.key(&it.key);
        self.visit_expression(&it.value);
    }

    fn visit_object_method_property(&mut self, it: &ObjectMethodProperty<'a>) {
        self.key(&it.key);
    }

    fn visit_binding_property(&mut self, it: &BindingProperty<'a>) {
        self.key(&it.key);
        self.visit_binding_pattern(&it.value);
    }

    fn visit_assignment_target_property_property(
        &mut self,
        it: &AssignmentTargetPropertyProperty<'a>,
    ) {
        self.key(&it.name);
        self.visit_assignment_target_maybe_default(&it.binding);
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        if let Some(base) = &it.heritage {
            self.visit_expression(&base.expression);
            if it.r#type == ClassType::ClassExpression {
                self.reads_context();
            }
        }
        self.visit_class_body(&it.body);
    }

    fn visit_class_body(&mut self, it: &ClassBody<'a>) {
        // Every computed key is evaluated before any static initializer or block.
        for member in &it.body {
            if let Some(key) = member.property_key() {
                self.key(key);
            }
        }
        for member in &it.body {
            match member {
                ClassElement::StaticBlock(block) => self.visit_static_block(block),
                ClassElement::PropertyDefinition(property) if property.r#static => {
                    if let Some(value) = &property.value {
                        self.visit_expression(value);
                    }
                }
                _ => {}
            }
        }
    }

    fn visit_conditional_expression(&mut self, it: &ConditionalExpression<'a>) {
        self.visit_expression(&it.test);
        let (pending, restored) = (self.pending.clone(), self.restored);
        self.visit_expression(&it.consequent);
        let consequent = (
            std::mem::replace(&mut self.pending, pending),
            std::mem::replace(&mut self.restored, restored),
        );
        self.visit_expression(&it.alternate);
        self.pending.extend(consequent.0);
        self.restored |= consequent.1;
    }

    fn visit_do_while_statement(&mut self, it: &DoWhileStatement<'a>) {
        self.within_loop(|w| walk::walk_do_while_statement(w, it));
    }

    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) {
        self.within_loop(|w| walk::walk_for_in_statement(w, it));
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        if it.r#await {
            self.reads_context();
            self.for_await = true;
            self.restored = true;
        }
        self.within_loop(|w| walk::walk_for_of_statement(w, it));
    }

    fn visit_for_statement(&mut self, it: &ForStatement<'a>) {
        self.within_loop(|w| walk::walk_for_statement(w, it));
    }

    fn visit_while_statement(&mut self, it: &WhileStatement<'a>) {
        self.within_loop(|w| walk::walk_while_statement(w, it));
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if let Some(init) = &it.init {
            self.visit_expression(init);
        }
        if !it.id.is_binding_identifier() {
            self.visit_binding_pattern(&it.id);
            self.reads_context();
        }
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        walk::walk_import_expression(self, it);
        self.reads_context();
    }

    fn visit_member_expression(&mut self, it: &MemberExpression<'a>) {
        walk::walk_member_expression(self, it);
        self.reads_context();
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        walk::walk_new_expression(self, it);
        self.reads_context();
    }

    fn visit_spread_element(&mut self, it: &SpreadElement<'a>) {
        walk::walk_spread_element(self, it);
        self.reads_context();
    }

    fn visit_tagged_template_expression(&mut self, it: &TaggedTemplateExpression<'a>) {
        walk::walk_tagged_template_expression(self, it);
        self.reads_context();
    }

    fn visit_update_expression(&mut self, it: &UpdateExpression<'a>) {
        walk::walk_update_expression(self, it);
        self.reads_context();
    }
}

/// Upstream `is_context_free_internal_call`: a call of the runtime that reads neither state nor
/// the context, whose callee is not evaluated for either.
fn is_context_free(call: &CallExpression<'_>) -> bool {
    let Expression::StaticMemberExpression(callee) = &call.callee else {
        return false;
    };
    let Expression::Identifier(object) = &callee.object else {
        return false;
    };
    match (object.name.as_str(), callee.property.name.as_str()) {
        ("$", "escape" | "html") => true,
        ("$$renderer", "push") => {
            matches!(call.arguments.as_slice(), [only] if !matches!(
                only,
                Argument::ArrowFunctionExpression(_) | Argument::FunctionExpression(_)
            ))
        }
        _ => false,
    }
}

/// Makes the `await`s of `saved` and each `for await` restore the context.
struct Save<'s, 'o> {
    b: &'s Builder<'o>,
    saved: &'s FxHashSet<usize>,
}

impl<'o> Save<'_, 'o> {
    /// `for await (l of $.for_await(r, $$restore, $.unsave)) { try { $$restore(); … } finally {
    /// $.unsave(); } }`: the iterator's methods and the body each run with the context, and the
    /// `await`s between them without it.
    fn for_await(&mut self, it: &mut ForOfStatement<'o>) {
        walk_mut::walk_for_of_statement(self, it);
        let b = self.b;
        let unsave = || b.member(b.id("$"), "unsave");
        let right = it.right.take_in(b);
        it.right = b.runtime("for_await", [right, b.id("$$restore"), unsave()]);
        let restore = b.statement(b.call(b.id("$$restore"), []));
        let body = match it.body.take_in(b) {
            Statement::BlockStatement(block) => block.unbox().body.into_iter().collect(),
            Statement::EmptyStatement(_) => Vec::new(),
            statement => vec![statement],
        };
        let iteration = try_finally(b, std::iter::once(restore).chain(body), unsave());
        it.body = b.block([iteration]);
    }
}

impl<'o> VisitMut<'o> for Save<'_, 'o> {
    fn visit_function(&mut self, _: &mut Function<'o>, _: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _: &mut ArrowFunctionExpression<'o>) {}

    fn visit_statement(&mut self, it: &mut Statement<'o>) {
        let b = self.b;
        match it {
            Statement::ForOfStatement(statement) if statement.r#await => {
                self.for_await(statement);
                *it = try_finally(b, [it.take_in(b)], b.id("$$restore"));
            }
            // The label stays on the loop, which a `continue` names.
            Statement::LabeledStatement(labeled)
                if !matches!(labeled.body, Statement::TryStatement(_)) =>
            {
                self.visit_statement(&mut labeled.body);
                if let Statement::TryStatement(wrapped) = &mut labeled.body {
                    let r#loop = wrapped.block.body[0].take_in(b);
                    let mut wrapped = std::mem::replace(&mut labeled.body, r#loop);
                    let labeled = it.take_in(b);
                    if let Statement::TryStatement(wrapped) = &mut wrapped {
                        wrapped.block.body[0] = labeled;
                    }
                    *it = wrapped;
                }
            }
            _ => walk_mut::walk_statement(self, it),
        }
    }

    fn visit_expression(&mut self, it: &mut Expression<'o>) {
        walk_mut::walk_expression(self, it);
        if let Expression::AwaitExpression(awaited) = it
            && self.saved.contains(&address(awaited))
        {
            let b = self.b;
            awaited.argument = b.runtime("save", [awaited.argument.take_in(b)]);
            *it = b.call(it.take_in(b), []);
        }
    }
}

#[cfg(test)]
mod tests;
