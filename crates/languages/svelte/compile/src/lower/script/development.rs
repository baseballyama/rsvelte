//! The checks a development build adds as it rewrites a script: `$inspect`, the equality,
//! `await` and `console` wraps, and the member writes `$.assign` leaves as they are.

use oxc_allocator::TakeIn;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, BinaryOperator, Expression, ForOfStatement, MemberExpression,
};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::Span;

use super::ScriptRewrite;
use crate::input::Target;
use crate::lower::builder::Runtime;

impl<'o> ScriptRewrite<'_, 'o> {
    /// `e`, an element's event handler or a value a component is passed: upstream leaves the
    /// write a callback in it makes as it is.
    pub(in crate::lower) fn callbacks(
        &mut self,
        e: &Expression<'_>,
        exempt: Exempt,
    ) -> Expression<'o> {
        fn body<'e, 'a>(e: &'e Expression<'a>) -> Option<&'e Expression<'a>> {
            match e.get_inner_expression() {
                Expression::ArrowFunctionExpression(arrow) => {
                    arrow.get_expression().map(Expression::get_inner_expression)
                }
                _ => None,
            }
        }
        let exempted: Vec<&Expression<'_>> = match e.get_inner_expression() {
            assignment @ Expression::AssignmentExpression(_) if exempt.direct => vec![assignment],
            arrow @ Expression::ArrowFunctionExpression(_) if exempt.arrow => {
                body(arrow).into_iter().collect()
            }
            Expression::SequenceExpression(sequence) if exempt.sequence => {
                sequence.expressions.iter().filter_map(body).collect()
            }
            _ => Vec::new(),
        };
        for e in exempted {
            if let Expression::AssignmentExpression(assignment) = e {
                self.unchecked.push(assignment.span);
            }
        }
        self.expression(e)
    }

    /// Upstream's `$inspect(…)` or `$inspect(…).with(inspector)` in development: the client
    /// inspects the values whenever they change, and the server logs them once.
    pub(super) fn inspect_call(&mut self, it: &mut Expression<'o>, plain: bool) -> Expression<'o> {
        use crate::lower::dev::{call, rest_arrow, spread};
        let b = self.b;
        let Expression::CallExpression(outer) = it else {
            unreachable!("a rune is a call")
        };
        let (values, inspector) = if plain {
            (outer.arguments.take_in(b), None)
        } else {
            let mut inspector = outer.arguments.take_in(b);
            let Some(Expression::CallExpression(inner)) = outer
                .callee
                .as_member_expression_mut()
                .map(MemberExpression::object_mut)
            else {
                unreachable!("`$inspect(…).with` calls a member of the call")
            };
            let inspector = inspector.drain(..).next().map(Argument::into_expression);
            (inner.arguments.take_in(b), inspector)
        };
        let mut values = values;
        for value in &mut values {
            self.visit_argument(value);
        }
        let inspector = inspector.map(|mut inspector| {
            self.visit_expression(&mut inspector);
            inspector
        });
        let inspector = inspector.unwrap_or_else(|| b.member(b.id("console"), "log"));
        match self.target {
            Target::Client => {
                let logs = call(b, inspector, [spread(b, b.id("$$args"))]);
                let mut arguments = vec![
                    b.arrow(
                        b.parameters([]),
                        b.array_of(values.into_iter().map(element)),
                    ),
                    rest_arrow(b, "$$args", logs),
                ];
                if plain {
                    arguments.push(b.boolean(true));
                }
                b.runtime("inspect", arguments)
            }
            Target::Server if plain => {
                let arguments = std::iter::once(b.string("$inspect(").into())
                    .chain(values)
                    .chain([b.string(")").into()]);
                call(b, inspector, arguments)
            }
            Target::Server => {
                let arguments = std::iter::once(b.string("init").into()).chain(values);
                call(b, inspector, arguments)
            }
        }
    }

    /// Upstream `is_ignored` for a script node.
    pub(super) fn ignored(&self, span: Span, code: &str) -> bool {
        self.tracker.is_some_and(|t| t.script_ignored(span, code))
    }

    /// Whether this rewrite adds the client's development checks.
    pub(super) fn client_dev(&self) -> bool {
        self.dev && self.target == Target::Client
    }

    /// Upstream's development `BinaryExpression`: an equality compares through the runtime,
    /// which warns when one side is a state proxy.
    pub(super) fn compared(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        let Expression::BinaryExpression(binary) = it else {
            return None;
        };
        let (method, negated) = match binary.operator {
            BinaryOperator::StrictEquality => ("strict_equals", false),
            BinaryOperator::StrictInequality => ("strict_equals", true),
            BinaryOperator::Equality => ("equals", false),
            BinaryOperator::Inequality => ("equals", true),
            _ => return None,
        };
        if !self.client_dev() {
            return None;
        }
        let b = self.b;
        let mut left = binary.left.take_in(b);
        let mut right = binary.right.take_in(b);
        self.visit_expression(&mut left);
        self.visit_expression(&mut right);
        let mut arguments = vec![left, right];
        if negated {
            arguments.push(b.boolean(false));
        }
        Some(b.runtime(method, arguments))
    }

    /// Upstream's development `AwaitExpression`: in an async function the client notes which
    /// values are read while it waits, without tracking them.
    pub(super) fn awaited(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        let Expression::AwaitExpression(awaited) = it else {
            return None;
        };
        if !self.client_dev()
            || !self.within.awaits
            || self.ignored(awaited.span, "await_reactivity_loss")
        {
            return None;
        }
        let b = self.b;
        let mut argument = awaited.argument.take_in(b);
        self.visit_expression(&mut argument);
        awaited.argument = b.runtime("track_reactivity_loss", [argument]);
        Some(b.call(it.take_in(b), []))
    }

    /// Upstream's development `ForOfStatement`: as [`Self::awaited`], for each value a
    /// `for await` of an async function waits for.
    pub(super) fn for_awaited(&mut self, it: &mut ForOfStatement<'o>) {
        if self.assigns_in_body(it) {
            return;
        }
        walk_mut::walk_for_of_statement(self, it);
        if it.r#await
            && self.experimental_async
            && self.client_dev()
            && self.within.awaits
            && !self.ignored(it.span, "await_reactivity_loss")
        {
            let b = self.b;
            it.right = b.runtime("for_await_track_reactivity_loss", [it.right.take_in(b)]);
        }
    }

    /// `f` outside any async function, as upstream visits a `$derived`'s argument.
    pub(super) fn outside_async<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let awaits = std::mem::replace(&mut self.within.awaits, false);
        let out = f(self);
        self.within.awaits = awaits;
        out
    }

    /// Upstream's development `console` call: the client logs a value that holds state as a
    /// snapshot, so that the log shows what it was.
    pub(super) fn logged(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        const METHODS: &[&str] = &[
            "debug",
            "dir",
            "error",
            "group",
            "groupCollapsed",
            "info",
            "log",
            "trace",
            "warn",
        ];
        if !self.client_dev() {
            return None;
        }
        let Expression::CallExpression(call) = it else {
            return None;
        };
        let Expression::StaticMemberExpression(callee) = &call.callee else {
            return None;
        };
        let method = callee.property.name.as_str();
        let console = matches!(&callee.object, Expression::Identifier(object)
            if object.name == "console" && self.res.symbol(object).is_none());
        if !console || !METHODS.contains(&method) {
            return None;
        }
        let mut evaluator = rsvelte_svelte_semantic::evaluate::Evaluator::new(self.res);
        let unknown = call.arguments.iter().any(|argument| match argument {
            Argument::SpreadElement(_) => true,
            argument => evaluator.evaluate(argument.to_expression()).has_unknown,
        });
        if !unknown {
            return None;
        }
        let b = self.b;
        let method = b.str(method);
        let callee = call.callee.take_in(b);
        let mut values = vec![Argument::from(b.string(method))];
        for mut argument in call.arguments.take_in(b) {
            self.visit_argument(&mut argument);
            values.push(argument);
        }
        let log = b.member(b.id("$"), "log_if_contains_state");
        let logged = crate::lower::dev::call(b, log, values);
        let mut wrapped =
            crate::lower::dev::call(b, callee, [crate::lower::dev::spread(b, logged)]);
        // Upstream keeps the call node, and with it a `/* @__PURE__ */` before it.
        if let Expression::CallExpression(wrapped) = &mut wrapped {
            wrapped.pure = call.pure;
        }
        Some(wrapped)
    }
}

/// Where upstream's development `AssignmentExpression` leaves an attribute's write without
/// `$.assign`, which it decides on the node types of the path to the write.
#[derive(Clone, Copy, Default)]
pub(in crate::lower) struct Exempt {
    /// The write is the whole value.
    pub direct: bool,
    /// The write is the body of an arrow that is the whole value.
    pub arrow: bool,
    /// The write is the body of an arrow in a sequence that is the whole value.
    pub sequence: bool,
}

impl Exempt {
    /// An element's `bind:`.
    pub(in crate::lower) const BINDING: Self = Self {
        direct: true,
        arrow: true,
        sequence: true,
    };
    /// An element's event attribute.
    pub(in crate::lower) const HANDLER: Self = Self {
        arrow: true,
        ..Self::NONE
    };
    pub(in crate::lower) const NONE: Self = Self {
        direct: false,
        arrow: false,
        sequence: false,
    };

    /// A component's attribute: a lone arrow only where the component is a fragment's child
    /// rather than an element's, and nothing on `<svelte:self>`.
    pub(in crate::lower) const fn component(self_reference: bool, in_fragment: bool) -> Self {
        if self_reference {
            return Self::NONE;
        }
        Self {
            direct: true,
            arrow: in_fragment,
            sequence: true,
        }
    }
}

fn element(argument: Argument<'_>) -> ArrayExpressionElement<'_> {
    match argument {
        Argument::SpreadElement(spread) => ArrayExpressionElement::SpreadElement(spread),
        argument => argument.into_expression().into(),
    }
}
