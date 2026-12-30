//! Upstream `transform_body`: an instance script with a top-level `await` runs in steps, so that
//! the component renders what it can while they wait.

use oxc_allocator::{ArenaBox, CloneIn, GetAllocator};
use oxc_ast::ast::{
    ArrayAssignmentTargetElement, ArrayPatternElement, AssignmentOperator, AssignmentTarget,
    AssignmentTargetMaybeDefault, AssignmentTargetProperty, AssignmentTargetRest, BindingPattern,
    BindingRestElement, Class, ClassType, Declaration, Expression, IdentifierReference, Statement,
    UnaryOperator, VariableDeclaration, VariableDeclarationKind, VariableDeclarator,
};
use oxc_ast_visit::VisitMut;
use oxc_span::{GetSpan, SPAN};
use rustc_hash::FxHashSet;

use super::ScriptRewrite;
use super::program::lower_declarator;
use super::statements::{Inspect, inspect, removed_on_server};
use crate::input::Target;
use crate::lower::Builder;
use crate::lower::async_arrow::{Body, async_arrow, awaits as awaits_in, pattern_awaits};
use crate::lower::blockers::InstanceBody;
use crate::lower::builder::{Runtime, unthunk};
use crate::lower::names::Names;

/// What one step runs, a part of it.
#[derive(Clone, Copy)]
pub(super) enum Part<'t> {
    Statement(&'t Statement<'t>),
    /// A declaration the script exports.
    Declaration(&'t Declaration<'t>),
    Declarator(&'t VariableDeclarator<'t>),
}

/// The parts of each step of an instance script, collected as its other statements are lowered.
pub(super) struct Steps<'b, 't> {
    body: Option<&'b InstanceBody>,
    parts: Vec<Vec<Part<'t>>>,
}

impl<'b, 't> Steps<'b, 't> {
    pub(super) fn new(body: Option<&'b InstanceBody>) -> Self {
        Self {
            body,
            parts: (body.iter().flat_map(|body| &body.steps))
                .map(|_| Vec::new())
                .collect(),
        }
    }

    /// Keeps the part at `start` for its step; returns it when it runs in none.
    pub(super) fn defer(&mut self, start: u32, part: Part<'t>) -> Option<Part<'t>> {
        match self.body.and_then(|body| body.step_of.get(&start)) {
            Some(&step) => {
                self.parts[step as usize].push(part);
                None
            }
            None => Some(part),
        }
    }

    /// `var a, b; var $$promises = $.run([…]);`
    pub(super) fn lower<'o>(
        self,
        rw: &mut ScriptRewrite<'_, 'o>,
        out: &mut Vec<Statement<'o>>,
        hoisted: &mut Vec<Statement<'o>>,
        names: &Names<'_>,
    ) {
        let b = rw.b;
        let Some(body) = self.body.filter(|body| !body.steps.is_empty()) else {
            return;
        };
        let declared = &body.hoisted;
        if !declared.is_empty() {
            let declarators =
                (declared.iter()).map(|(name, span)| b.declarator(b.binding_at(name, *span), None));
            out.push(b.declaration(VariableDeclarationKind::Var, declarators));
        }
        let declared: FxHashSet<&str> = declared.iter().map(|(name, _)| &**name).collect();
        let mut steps = Vec::with_capacity(self.parts.len());
        for (parts, &awaits) in self.parts.into_iter().zip(&body.steps) {
            let mut statements = Vec::new();
            for part in parts {
                lower_part(rw, part, &declared, &mut statements, hoisted, names);
            }
            steps.push(step(b, statements, awaits));
        }
        let run = match rw.target {
            Target::Client => b.member(b.id("$"), "run"),
            Target::Server => b.member(b.id("$$renderer"), "run"),
        };
        out.push(b.var("$$promises", b.call(run, [b.array(steps)])));
    }
}

/// The function that runs a step.
pub(in crate::lower) fn step<'o>(
    b: &Builder<'o>,
    mut statements: Vec<Statement<'o>>,
    awaits: bool,
) -> Expression<'o> {
    let body = match statements.as_slice() {
        // A step with nothing to run still counts.
        [] => return b.arrow(b.parameters([]), b.void0()),
        [Statement::ExpressionStatement(_)] => {
            let Some(Statement::ExpressionStatement(only)) = statements.pop() else {
                unreachable!("matched above")
            };
            Body::Expression(only.unbox().expression)
        }
        _ => Body::Block(statements),
    };
    match body {
        body if awaits => unthunk(async_arrow(b, b.parameters([]), body)),
        Body::Expression(e) => b.thunk(e),
        Body::Block(statements) => b.arrow_block(b.parameters([]), statements, false),
    }
}

/// Upstream `transform_async_node`.
fn lower_part<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    part: Part<'_>,
    declared: &FxHashSet<&str>,
    out: &mut Vec<Statement<'o>>,
    hoisted: &mut Vec<Statement<'o>>,
    names: &Names<'_>,
) {
    let b = rw.b;
    match part {
        Part::Declarator(d) => {
            let mut lowered = Vec::new();
            lower_declarator(rw, d, &mut lowered, hoisted, names);
            for d in lowered {
                // The temporaries of a destructuring stay in the step.
                let local = (d.id.get_binding_identifier())
                    .is_some_and(|id| !declared.contains(id.name.as_str()));
                out.push(if local {
                    b.declaration(VariableDeclarationKind::Var, [d])
                } else {
                    let value = d.init.unwrap_or_else(|| b.void0());
                    let target = assignment_target(b, d.id);
                    b.statement(b.assign(AssignmentOperator::Assign, target, value))
                });
            }
        }
        Part::Statement(Statement::ClassDeclaration(class))
        | Part::Declaration(Declaration::ClassDeclaration(class)) => {
            out.push(lower_class(rw, class));
        }
        Part::Statement(statement @ Statement::ExpressionStatement(it)) => {
            // An effect runs in the browser only; the step still evaluates something.
            if rw.target == Target::Server && removed_on_server(rw.res, statement) {
                rw.removed.push(statement.span());
                let is_root =
                    (rw.res.rune(&it.expression)).is_some_and(|(r, _)| r == "$effect.root");
                let value = if is_root {
                    rw.expression(&it.expression)
                } else {
                    b.void0()
                };
                out.push(discarded(b, value));
                return;
            }
            if inspect(rw.res, statement).is_some_and(|i| i == Inspect::Trace || !rw.dev) {
                return;
            }
            let value = rw.expression(&it.expression);
            out.push(discarded(b, value));
        }
        Part::Statement(Statement::EmptyStatement(_)) => {}
        Part::Statement(statement) => {
            let lowered = rw.statement(statement);
            if !matches!(lowered, Statement::EmptyStatement(_)) {
                out.push(lowered);
            }
        }
        Part::Declaration(declaration) => {
            let mut declaration = declaration.clone_in_with_semantic_ids(b.allocator());
            rw.visit_declaration(&mut declaration);
            out.push(Statement::from(declaration));
        }
    }
}

/// A template declaration that runs in a step of its fragment's.
pub(in crate::lower) struct DeclarationStep<'o> {
    /// The names it declares, without their values.
    pub(in crate::lower) declared: Vec<Statement<'o>>,
    /// The function that assigns them.
    pub(in crate::lower) run: Expression<'o>,
}

/// Upstream `build_async_declaration_parts`.
pub(in crate::lower) fn declaration_step<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    declaration: &VariableDeclaration<'_>,
    names: &Names<'_>,
) -> DeclarationStep<'o> {
    let b = rw.b;
    let mut lowered = Vec::with_capacity(declaration.declarations.len());
    let mut hoisted = Vec::new();
    for d in &declaration.declarations {
        lower_declarator(rw, d, &mut lowered, &mut hoisted, names);
    }
    let kind = match declaration.kind {
        VariableDeclarationKind::Var => VariableDeclarationKind::Var,
        _ => VariableDeclarationKind::Let,
    };
    let mut declared = Vec::new();
    let mut assignments = Vec::with_capacity(lowered.len());
    let mut awaits = false;
    for d in lowered {
        for id in d.id.get_binding_identifiers() {
            declared.push(b.declare(kind, &id.name, None));
        }
        if let Some(value) = d.init {
            awaits |= awaits_in(&value) || pattern_awaits(&d.id);
            let target = assignment_target(b, d.id);
            assignments.push(b.statement(b.assign(AssignmentOperator::Assign, target, value)));
        }
    }
    DeclarationStep {
        declared,
        run: step(b, assignments, awaits),
    }
}

/// `void value;`, or `await …;` as it is: a step returns nothing but the promise it waits for.
fn discarded<'o>(b: &Builder<'o>, value: Expression<'o>) -> Statement<'o> {
    b.statement(match value {
        value @ Expression::AwaitExpression(_) => value,
        value => b.unary(UnaryOperator::Void, value),
    })
}

/// `Name = class Name { … };`
fn lower_class<'o>(rw: &mut ScriptRewrite<'_, 'o>, class: &Class<'_>) -> Statement<'o> {
    let b = rw.b;
    let mut class = class.clone_in_with_semantic_ids(b.allocator());
    rw.visit_class(&mut class);
    class.r#type = ClassType::ClassExpression;
    let id = class.id.as_ref().expect("a statement's class has a name");
    let (name, span) = (id.name.as_str(), id.span);
    b.statement(b.assign_name_at(name, span, Expression::ClassExpression(b.alloc(class))))
}

/// The declared `pattern`, as the target of an assignment.
pub(super) fn assignment_target<'o>(
    b: &Builder<'o>,
    pattern: BindingPattern<'o>,
) -> AssignmentTarget<'o> {
    match pattern {
        BindingPattern::BindingIdentifier(id) => {
            AssignmentTarget::new_assignment_target_identifier(id.span, id.name, b)
        }
        BindingPattern::ObjectPattern(pattern) => {
            let pattern = pattern.unbox();
            let properties = pattern
                .properties
                .into_iter()
                .map(|p| match (p.shorthand, p.value) {
                    (true, BindingPattern::BindingIdentifier(id)) => {
                        shorthand(b, p.span, id.name.as_str(), id.span, None)
                    }
                    (true, BindingPattern::AssignmentPattern(d))
                        if d.left.is_binding_identifier() =>
                    {
                        let d = d.unbox();
                        let id = d.left.get_binding_identifier().expect("the guard matched");
                        shorthand(b, p.span, id.name.as_str(), id.span, Some(d.right))
                    }
                    (_, value) => {
                        let binding = maybe_default(b, value);
                        AssignmentTargetProperty::new_assignment_target_property_property(
                            p.span, p.key, binding, b,
                        )
                    }
                });
            let rest = pattern.rest.map(|r| rest(b, r));
            AssignmentTarget::new_object_assignment_target(pattern.span, b.vec(properties), rest, b)
        }
        BindingPattern::ArrayPattern(pattern) => {
            let pattern = pattern.unbox();
            let elements = pattern.elements.into_iter().map(|element| match element {
                ArrayPatternElement::Elision(hole) => ArrayAssignmentTargetElement::Elision(hole),
                element => maybe_default(b, element.into_binding_pattern()).into(),
            });
            let rest = pattern.rest.map(|r| rest(b, r));
            AssignmentTarget::new_array_assignment_target(pattern.span, b.vec(elements), rest, b)
        }
        BindingPattern::AssignmentPattern(_) => {
            unreachable!("a default value is inside a pattern")
        }
    }
}

fn shorthand<'o>(
    b: &Builder<'o>,
    span: oxc_span::Span,
    name: &str,
    at: oxc_span::Span,
    default: Option<Expression<'o>>,
) -> AssignmentTargetProperty<'o> {
    let binding = IdentifierReference::new(at, b.str(name), b);
    AssignmentTargetProperty::new_assignment_target_property_identifier(span, binding, default, b)
}

fn maybe_default<'o>(
    b: &Builder<'o>,
    pattern: BindingPattern<'o>,
) -> AssignmentTargetMaybeDefault<'o> {
    match pattern {
        BindingPattern::AssignmentPattern(d) => {
            let d = d.unbox();
            let target = assignment_target(b, d.left);
            AssignmentTargetMaybeDefault::new_assignment_target_with_default(
                d.span, target, d.right, b,
            )
        }
        pattern => assignment_target(b, pattern).into(),
    }
}

fn rest<'o>(
    b: &Builder<'o>,
    rest: ArenaBox<'o, BindingRestElement<'o>>,
) -> ArenaBox<'o, AssignmentTargetRest<'o>> {
    AssignmentTargetRest::boxed(SPAN, assignment_target(b, rest.unbox().argument), b)
}
