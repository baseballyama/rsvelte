//! Upstream `visit_assignment_expression` of a destructuring assignment: one assignment per path,
//! each through the transforms a plain assignment takes.

use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentOperator, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetProperty, AssignmentTargetPropertyIdentifier, AwaitExpression, BindingPattern,
    Class, Expression, Function, IdentifierReference, ObjectMethodKind, PropertyKey,
    SimpleAssignmentTarget, Statement,
};
use oxc_ast_visit::{Visit, VisitMut, walk_mut};
use oxc_syntax::scope::ScopeFlags;
use rsvelte_svelte_semantic::resolve::BindingKind;

use super::ScriptRewrite;
use super::writes::mutates_signal;
use crate::input::Target;
use crate::lower::Builder;
use crate::lower::builder::Runtime;
use crate::lower::javascript::{is_simple_expression, literal_key_name};
use crate::lower::names::Names;

impl<'o> ScriptRewrite<'_, 'o> {
    /// The rewritten destructuring assignment `it`, or `None` when no path it writes is
    /// transformed and it stays as written; `standalone` when it is a statement of its own.
    pub(super) fn pattern_assign(
        &mut self,
        it: &Expression<'o>,
        standalone: bool,
    ) -> Option<Expression<'o>> {
        let Expression::AssignmentExpression(assignment) = it else {
            return None;
        };
        if !matches!(
            assignment.left,
            AssignmentTarget::ArrayAssignmentTarget(_)
                | AssignmentTarget::ObjectAssignmentTarget(_)
        ) {
            return None;
        }
        let names = self.names?;
        let b = self.b;
        let mut value = assignment.right.clone_in_with_semantic_ids(b.allocator());
        self.visit_expression(&mut value);
        // A computed key may yield, which only the generator itself can.
        if self.within.generator && writes_only_names(&assignment.left) {
            let mut left = assignment.left.clone_in_with_semantic_ids(b.allocator());
            self.set_through_setters(&mut left);
            self.visit_assignment_target(&mut left);
            return Some(b.assign(AssignmentOperator::Assign, left, value));
        }
        let cached = match &value {
            Expression::Identifier(name) => {
                (self.res.symbol(name)).is_some_and(|symbol| self.res.reassigned(symbol))
            }
            _ => true,
        };
        let rhs = if cached {
            b.id("$$value")
        } else {
            value.clone_in(b.allocator())
        };
        let left = assignment.left.clone_in_with_semantic_ids(b.allocator());
        let mut extract = Extract {
            b,
            names,
            steps: Vec::new(),
        };
        extract.target(left, rhs.clone_in(b.allocator()));
        let steps = extract.steps;
        let in_block = cached || steps.iter().any(|s| matches!(s, Step::Temporary(..)));
        let mut asynchronous = is_expression_async(&value);
        let mut changed = false;
        let mut statements = Vec::new();
        let mut assignments = Vec::new();
        for step in steps {
            match step {
                Step::Temporary(name, mut value) => {
                    self.visit_expression(&mut value);
                    asynchronous |= is_expression_async(&value);
                    statements.push(b.var(&name, value));
                }
                Step::Write(target, value) => {
                    let (write, transformed) = self.pattern_write(target, value);
                    changed |= transformed;
                    asynchronous |= is_expression_async(&write);
                    if in_block {
                        statements.push(b.statement(write));
                    } else {
                        assignments.push(write);
                    }
                }
            }
        }
        if !changed {
            return None;
        }
        if !in_block {
            if !standalone {
                assignments.push(rhs);
            }
            return Some(b.sequence(assignments));
        }
        if !standalone {
            statements.push(b.return_(Some(rhs.clone_in(b.allocator()))));
        }
        let Expression::Identifier(parameter) = &rhs else {
            unreachable!("the value is a name or `$$value`")
        };
        let iife = b.arrow_block(
            b.formal_parameters([b.parameter(b.binding_at(&parameter.name, parameter.span))]),
            statements,
            asynchronous,
        );
        let call = b.call(b.parenthesized(iife), [value]);
        Some(if asynchronous {
            Expression::new_await_expression(oxc_span::SPAN, call, b)
        } else {
            call
        })
    }

    /// The rewritten write of one path, and whether a transform took part in it.
    fn pattern_write(
        &mut self,
        target: AssignmentTarget<'o>,
        value: Expression<'o>,
    ) -> (Expression<'o>, bool) {
        let mut e = self.b.assign(AssignmentOperator::Assign, target, value);
        let mutates = self.target == Target::Client
            && matches!(&e, Expression::AssignmentExpression(a)
            if a.left.as_member_expression().is_some_and(|m| {
                mutates_signal(self.res, self.accessors, m.object())
            }));
        let rewritten = (self.class_assign(&mut e))
            .or_else(|| self.store_assign(&mut e))
            .or_else(|| self.assign(&mut e));
        if let Some(rewritten) = rewritten {
            return (rewritten, true);
        }
        self.holding(&mut e, walk_mut::walk_expression);
        (e, mutates)
    }

    /// Upstream `with_setters`: native destructuring that writes each name with a transform
    /// through a setter, whose body takes the usual one.
    fn set_through_setters(&self, target: &mut AssignmentTarget<'o>) {
        let b = self.b;
        match target {
            AssignmentTarget::AssignmentTargetIdentifier(name) => {
                if self.writes_plainly(name) {
                    return;
                }
                let name =
                    SimpleAssignmentTarget::AssignmentTargetIdentifier(oxc_allocator::Box::new_in(
                        name.clone_in_with_semantic_ids(b.allocator()).unbox(),
                        b,
                    ));
                let write = b.assign(AssignmentOperator::Assign, name.into(), b.id("$$value"));
                let setter = b.accessor(
                    ObjectMethodKind::Set,
                    "value",
                    b.parameters(["$$value"]),
                    [b.statement(write)],
                );
                let member = b
                    .member(b.object([setter]), "value")
                    .into_member_expression();
                *target = SimpleAssignmentTarget::from(member).into();
            }
            AssignmentTarget::ArrayAssignmentTarget(array) => {
                for element in array
                    .elements
                    .iter_mut()
                    .filter_map(|e| e.as_assignment_target_maybe_default_mut())
                {
                    self.set_element_through_setters(element);
                }
                if let Some(rest) = &mut array.rest {
                    self.set_through_setters(&mut rest.target);
                }
            }
            AssignmentTarget::ObjectAssignmentTarget(object) => {
                for property in &mut object.properties {
                    if let AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(p) =
                        property
                        && !self.writes_plainly(&p.binding)
                    {
                        *property = spelled_out(b, p);
                    }
                    if let AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) = property
                    {
                        self.set_element_through_setters(&mut p.binding);
                    }
                }
                if let Some(rest) = &mut object.rest {
                    self.set_through_setters(&mut rest.target);
                }
            }
            _ => {}
        }
    }

    /// Whether a write of `name` has no transform.
    fn writes_plainly(&self, name: &IdentifierReference<'_>) -> bool {
        (self.res.symbol(name))
            .is_some_and(|symbol| self.res.binding(symbol).kind == BindingKind::Normal)
    }

    fn set_element_through_setters(&self, element: &mut AssignmentTargetMaybeDefault<'o>) {
        if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) = element {
            self.set_through_setters(&mut d.binding);
        } else if let Some(target) = element.as_assignment_target_mut() {
            self.set_through_setters(target);
        }
    }
}

/// `{ name = init }` as `{ name: name = init }`.
fn spelled_out<'o>(
    b: &Builder<'o>,
    p: &AssignmentTargetPropertyIdentifier<'o>,
) -> AssignmentTargetProperty<'o> {
    let name = SimpleAssignmentTarget::AssignmentTargetIdentifier(oxc_allocator::Box::new_in(
        p.binding.clone_in_with_semantic_ids(b.allocator()),
        b,
    ));
    let target = AssignmentTarget::from(name);
    let binding = match &p.init {
        Some(init) => AssignmentTargetMaybeDefault::new_assignment_target_with_default(
            oxc_span::SPAN,
            target,
            init.clone_in_with_semantic_ids(b.allocator()),
            b,
        ),
        None => AssignmentTargetMaybeDefault::from(target),
    };
    let key = PropertyKey::new_static_identifier(p.binding.span, p.binding.name, b);
    AssignmentTargetProperty::new_assignment_target_property_property(
        oxc_span::SPAN,
        key,
        binding,
        b,
    )
}

/// Whether every target `target` writes is a name.
fn writes_only_names(target: &AssignmentTarget<'_>) -> bool {
    let element = |element: &AssignmentTargetMaybeDefault<'_>| match element {
        AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => {
            writes_only_names(&d.binding)
        }
        element => element.as_assignment_target().is_none_or(writes_only_names),
    };
    match target {
        AssignmentTarget::AssignmentTargetIdentifier(_) => true,
        AssignmentTarget::ArrayAssignmentTarget(array) => {
            (array.elements.iter())
                .filter_map(|e| e.as_assignment_target_maybe_default())
                .all(element)
                && (array.rest.as_ref()).is_none_or(|rest| writes_only_names(&rest.target))
        }
        AssignmentTarget::ObjectAssignmentTarget(object) => {
            object.properties.iter().all(|property| match property {
                AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(_) => true,
                AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                    element(&p.binding)
                }
            }) && (object.rest.as_ref()).is_none_or(|rest| writes_only_names(&rest.target))
        }
        _ => false,
    }
}

impl<'o> ScriptRewrite<'_, 'o> {
    /// `it`, walked; upstream's `is_standalone` asks whether a destructuring assignment is an
    /// expression statement's own.
    pub(super) fn statement_patterns(&mut self, it: &mut Statement<'o>) {
        if let Statement::ExpressionStatement(statement) = it
            && is_pattern_assignment(statement.expression.get_inner_expression())
        {
            self.holding(
                statement.expression.without_parentheses_mut(),
                |rw, e| match rw.pattern_assign(e, true) {
                    Some(assigned) => *e = assigned,
                    None => walk_mut::walk_expression(rw, e),
                },
            );
            return;
        }
        walk_mut::walk_statement(self, it);
    }
}

fn is_pattern_assignment(e: &Expression<'_>) -> bool {
    matches!(e, Expression::AssignmentExpression(a) if matches!(
        a.left,
        AssignmentTarget::ArrayAssignmentTarget(_) | AssignmentTarget::ObjectAssignmentTarget(_)
    ))
}

/// What a destructuring assignment does, in the order its pattern binds.
enum Step<'o> {
    /// Declares a `$$array`, or a `$$object` for a default value an object pattern destructures.
    Temporary(String, Expression<'o>),
    /// Writes the value a path reads.
    Write(AssignmentTarget<'o>, Expression<'o>),
}

/// Upstream `extract_paths_in_order` of an assignment's pattern: each written target with the
/// value it reads from the right-hand side.
struct Extract<'b, 'r, 'o> {
    b: &'b Builder<'o>,
    names: &'r Names<'r>,
    steps: Vec<Step<'o>>,
}

impl<'o> Extract<'_, '_, 'o> {
    fn temporary(&mut self, name: &str, value: Expression<'o>) -> String {
        let name = self.names.generate(name);
        self.steps.push(Step::Temporary(name.clone(), value));
        name
    }

    fn target(&mut self, target: AssignmentTarget<'o>, value: Expression<'o>) {
        let b = self.b;
        match target {
            AssignmentTarget::ArrayAssignmentTarget(array) => {
                let array = array.unbox();
                #[expect(clippy::cast_precision_loss, reason = "a pattern has few elements")]
                let length = |n: usize| b.number(n as f64);
                let mut arguments = vec![value];
                if array.rest.is_none() {
                    arguments.push(length(array.elements.len()));
                }
                // Upstream names each array as it meets it, even one it then leaves as written.
                let name = self.temporary("$$array", b.runtime("to_array", arguments));
                let count = array.elements.len();
                for (index, element) in array.elements.into_iter().enumerate() {
                    if let Ok(element) = AssignmentTargetMaybeDefault::try_from(element) {
                        self.element(element, b.computed(b.id(&name), length(index)));
                    }
                }
                if let Some(rest) = array.rest {
                    let value = b.call(b.member(b.id(&name), "slice"), [length(count)]);
                    self.target(rest.unbox().target, value);
                }
            }
            AssignmentTarget::ObjectAssignmentTarget(object) => {
                let object = object.unbox();
                let excluded: Vec<Expression<'o>> = if object.rest.is_some() {
                    object.properties.iter().map(|p| self.excluded(p)).collect()
                } else {
                    Vec::new()
                };
                for property in object.properties {
                    let value = value.clone_in(b.allocator());
                    match property {
                        AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(p) => {
                            let p = p.unbox();
                            // Upstream reads each key as written.
                            let read = b.member_at(value, &p.binding.name, p.binding.span);
                            let read = match p.init {
                                Some(init) => fallback(b, read, init),
                                None => read,
                            };
                            let name = SimpleAssignmentTarget::AssignmentTargetIdentifier(
                                oxc_allocator::Box::new_in(p.binding, b),
                            );
                            self.steps.push(Step::Write(name.into(), read));
                        }
                        AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                            let p = p.unbox();
                            let read = match p.name {
                                PropertyKey::StaticIdentifier(key) => {
                                    b.member_at(value, &key.name, key.span)
                                }
                                key => b.computed(value, b.key_expression(key)),
                            };
                            self.element(p.binding, read);
                        }
                    }
                }
                if let Some(rest) = object.rest {
                    let value = b.runtime("exclude_from_object", [value, b.array(excluded)]);
                    self.target(rest.unbox().target, value);
                }
            }
            target => self.steps.push(Step::Write(target, value)),
        }
    }

    fn element(&mut self, element: AssignmentTargetMaybeDefault<'o>, value: Expression<'o>) {
        match element {
            AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => {
                let d = d.unbox();
                let mut value = fallback(self.b, value, d.init);
                // All properties share one evaluation of the default value.
                if matches!(d.binding, AssignmentTarget::ObjectAssignmentTarget(_)) {
                    value = self.b.id(&self.temporary("$$object", value));
                }
                self.target(d.binding, value);
            }
            element => self.target(element.into_assignment_target(), value),
        }
    }

    /// A key `exclude_from_object` leaves out of the rest: its name as a string.
    fn excluded(&self, property: &AssignmentTargetProperty<'o>) -> Expression<'o> {
        let b = self.b;
        let key = match property {
            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(p) => {
                return b.string(&p.binding.name);
            }
            AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => &p.name,
        };
        if let Some(name) = literal_key_name(key) {
            return b.string(&name);
        }
        let key = key.as_expression().expect("a computed key");
        b.call(b.id("String"), [key.clone_in(b.allocator())])
    }
}

/// Upstream `build_fallback`, whose fallback the assignment's visit rewrites with the value.
fn fallback<'o>(
    b: &Builder<'o>,
    value: Expression<'o>,
    fallback: Expression<'o>,
) -> Expression<'o> {
    if is_simple_expression(&fallback) {
        return b.runtime("fallback", [value, fallback]);
    }
    if let Expression::AwaitExpression(awaited) = &fallback
        && is_simple_expression(&awaited.argument)
    {
        let Expression::AwaitExpression(awaited) = fallback else {
            unreachable!()
        };
        let call = b.runtime("fallback", [value, awaited.unbox().argument]);
        return Expression::new_await_expression(oxc_span::SPAN, call, b);
    }
    if is_expression_async(&fallback) {
        // Upstream's arrow drops the `async` of `async () => await x` when `x` does not await.
        let thunk = match fallback {
            Expression::AwaitExpression(awaited) if !is_expression_async(&awaited.argument) => {
                b.arrow(b.parameters([]), awaited.unbox().argument)
            }
            fallback => Expression::new_arrow_function_expression(
                oxc_span::SPAN,
                true,
                None,
                b.parameters([]),
                None,
                oxc_ast::ast::ArrowFunctionBody::from(fallback),
                b,
            ),
        };
        let call = b.runtime("fallback", [value, thunk, b.boolean(true)]);
        return Expression::new_await_expression(oxc_span::SPAN, call, b);
    }
    let thunk = match fallback {
        Expression::CallExpression(call)
            if call.arguments.is_empty()
                && !call.optional
                && matches!(call.callee, Expression::Identifier(_)) =>
        {
            call.unbox().callee
        }
        fallback => b.arrow(b.parameters([]), fallback),
    };
    b.runtime("fallback", [value, thunk, b.boolean(true)])
}

/// Upstream `is_expression_async`: an `await` outside any function `e` holds.
#[must_use]
pub fn is_expression_async(e: &Expression<'_>) -> bool {
    let mut finds = FindsAwait::default();
    finds.visit_expression(e);
    finds.0
}

/// Upstream `has_await_expression` of a pattern a declaration or a block binds.
pub(in crate::lower) fn awaits_in_pattern(pattern: &BindingPattern<'_>) -> bool {
    let mut finds = FindsAwait::default();
    finds.visit_binding_pattern(pattern);
    finds.0
}

#[derive(Default)]
struct FindsAwait(bool);

impl<'a> Visit<'a> for FindsAwait {
    fn visit_await_expression(&mut self, _: &AwaitExpression<'a>) {
        self.0 = true;
    }

    fn visit_function(&mut self, _: &Function<'a>, _: ScopeFlags) {}

    fn visit_arrow_function_expression(&mut self, _: &ArrowFunctionExpression<'a>) {}

    fn visit_class(&mut self, _: &Class<'a>) {}
}
