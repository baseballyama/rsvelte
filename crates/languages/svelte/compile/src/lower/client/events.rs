use oxc_ast::ast::{ArrowFunctionBody, Expression};
use rsvelte_svelte_semantic::compiler_syntax_tree::{Attribute, AttributeValue, Modifiers};
use rsvelte_typescript_tree::ExpressionIdentifier;

use super::{ClientCompilationContext, Lists, NodeVar, PASSIVE_EVENTS};
use crate::lower::builder::Runtime;
use crate::lower::script::Exempt;

const DELEGATED_EVENTS: &[&str] = &[
    "beforeinput",
    "click",
    "change",
    "dblclick",
    "contextmenu",
    "focusin",
    "focusout",
    "input",
    "keydown",
    "keyup",
    "mousedown",
    "mousemove",
    "mouseout",
    "mouseover",
    "mouseup",
    "pointerdown",
    "pointermove",
    "pointerout",
    "pointerover",
    "pointerup",
    "touchend",
    "touchmove",
    "touchstart",
];

/// Upstream `has_side_effects` of an event handler as written.
fn has_side_effects(e: &Expression<'_>) -> bool {
    match e.get_inner_expression() {
        Expression::CallExpression(_)
        | Expression::NewExpression(_)
        | Expression::AssignmentExpression(_)
        | Expression::UpdateExpression(_) => true,
        Expression::SequenceExpression(sequence) => {
            sequence.expressions.iter().any(has_side_effects)
        }
        _ => false,
    }
}

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `visit_event_attribute` + `build_event` + `build_event_handler` (non-dev).
    pub(super) fn event(
        &mut self,
        raw_name: &str,
        handler: ExpressionIdentifier,
        node: &NodeVar,
        l: &mut Lists<'o>,
    ) {
        self.event_on(raw_name, handler, node, true, l);
    }

    pub(super) fn event_on(
        &mut self,
        raw_name: &str,
        handler: ExpressionIdentifier,
        node: &NodeVar,
        allow_delegation: bool,
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        let mut event_name = &raw_name[2..];
        // Upstream decides delegation on the name with its `capture` suffix.
        let delegated = allow_delegation
            && !self.has_custom_renderer()
            && DELEGATED_EVENTS.contains(&event_name);
        let capture = if event_name.ends_with("capture")
            && event_name != "gotpointercapture"
            && event_name != "lostpointercapture"
        {
            event_name = &event_name[..event_name.len() - 7];
            true
        } else {
            false
        };
        // Upstream leaves the write of an element's handler unchecked, not a window's.
        let exempt = if allow_delegation {
            Exempt::HANDLER
        } else {
            Exempt::NONE
        };
        let handler_expression = self.event_handler(handler, exempt, l);
        if delegated && !self.events.iter().any(|e| e == event_name) {
            self.events.push(event_name.to_owned());
        }
        let x = if allow_delegation {
            node.id(b)
        } else {
            self.global_event_target(node.name())
        };
        let passive = PASSIVE_EVENTS.contains(&event_name).then_some(true);
        let call = self.build_event(
            event_name,
            x,
            handler_expression,
            capture,
            passive,
            delegated,
        );
        if allow_delegation {
            l.after.push(b.statement(call));
        } else {
            l.initializer.push(b.statement(call));
        }
    }

    fn event_handler(
        &self,
        handler: ExpressionIdentifier,
        exempt: Exempt,
        l: &mut Lists<'o>,
    ) -> Expression<'o> {
        let b = self.b;
        let dev = self.development.dev;
        let meta = self.an.meta(handler);
        let built = self.callback(
            self.javascript
                .get_expression(handler)
                .get_inner_expression(),
            exempt,
        );
        let source = self
            .javascript
            .get_expression(handler)
            .get_inner_expression();
        let symbol = match source {
            Expression::Identifier(i) => self.res.symbol(i),
            _ => None,
        };
        let not_import = symbol.is_none_or(|s| !self.res.scoping().symbol_flags(s).is_import());
        // The handler of a name a step assigns is read when the event fires.
        let waits = matches!(source, Expression::Identifier(name) if self.waits.blocks(name));
        // Upstream `binding.is_function()`: a function nothing reassigns or mutates.
        let function = symbol.is_some_and(|s| {
            self.res.binding(s).is_function && !self.res.reassigned(s) && self.res.mutations(s) == 0
        });
        match &built {
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => built,
            Expression::Identifier(_) if function || (!dev && not_import && !waits) => built,
            _ => {
                let mut h = built;
                if meta.has_call {
                    let identifier = self.names.generate("event_handler");
                    let derived = b.runtime("derived", [b.thunk(h)]);
                    l.initializer.push(b.var(&identifier, derived));
                    h = b.runtime("get", [b.id(&identifier)]);
                }
                let apply = if dev {
                    self.applied(source, h)
                } else {
                    b.optional_method_call(h, "apply", [b.this(), b.id("$$args")])
                };
                b.rest_function("$$args", [b.statement(apply)])
            }
        }
    }

    /// Upstream's development handler call, `$.apply(…)`, which warns when the handler is not a
    /// function and says where it was written.
    fn applied(&self, source: &Expression<'_>, handler: Expression<'o>) -> Expression<'o> {
        let b = self.b;
        let (line, column) = self.locate(oxc_span::GetSpan::span(source).start);
        let remove_parentheses = matches!(source, Expression::CallExpression(call)
            if call.arguments.is_empty() && matches!(call.callee, Expression::Identifier(_)));
        b.runtime_some(
            "apply",
            vec![
                Some(b.thunk(handler)),
                Some(b.this()),
                Some(b.id("$$args")),
                Some(b.id(&self.component_name)),
                Some(b.array([b.number(f64::from(line)), b.number(f64::from(column))])),
                has_side_effects(source).then(|| b.boolean(true)),
                remove_parentheses.then(|| b.boolean(true)),
            ],
        )
    }

    /// Upstream `OnDirective`: the `$.event` call, which the caller places.
    pub(super) fn event_directive(
        &mut self,
        attribute: &Attribute,
        target: &NodeVar,
        global: bool,
        lists: &mut Lists<'o>,
    ) -> Expression<'o> {
        let b = self.b;
        let AttributeValue::On { handler, modifiers } = attribute.value else {
            unreachable!("an event directive")
        };
        let mut handler = self.directive_handler(handler, Exempt::NONE, lists);
        for (modifier, method) in [
            (Modifiers::STOP_PROPAGATION, "stopPropagation"),
            (
                Modifiers::STOP_IMMEDIATE_PROPAGATION,
                "stopImmediatePropagation",
            ),
            (Modifiers::PREVENT_DEFAULT, "preventDefault"),
            (Modifiers::SELF, "self"),
            (Modifiers::TRUSTED, "trusted"),
            (Modifiers::ONCE, "once"),
        ] {
            if modifiers.contains(modifier) {
                handler = b.runtime(method, [handler]);
            }
        }
        let target = if global {
            self.global_event_target(target.name())
        } else {
            target.id(b)
        };
        let passive = if modifiers.contains(Modifiers::PASSIVE) {
            Some(true)
        } else if modifiers.contains(Modifiers::NONPASSIVE) {
            Some(false)
        } else {
            None
        };
        let name = attribute.name.text(self.source_text);
        let capture = modifiers.contains(Modifiers::CAPTURE);
        self.build_event(name, target, handler, capture, passive, false)
    }

    /// Upstream `build_event`: `$.event(name, target, handler, capture?, passive?)`, or
    /// `$.delegated` for an event the root listens for.
    fn build_event(
        &self,
        name: &str,
        target: Expression<'o>,
        handler: Expression<'o>,
        capture: bool,
        passive: Option<bool>,
        delegated: bool,
    ) -> Expression<'o> {
        let b = self.b;
        // A development build names an arrow handler after its event, for the stack traces.
        let handler = match handler {
            Expression::ArrowFunctionExpression(arrow) if self.development.dev => {
                let arrow = arrow.unbox();
                let name = self.names.generate(name);
                let function = b.function_expression(Some(&name), arrow.params, [], arrow.r#async);
                let Expression::FunctionExpression(mut function) = function else {
                    unreachable!("a function expression")
                };
                // The body moves whole, its directives with it.
                function.body = Some(match arrow.body {
                    ArrowFunctionBody::FunctionBody(body) => body,
                    body => b.function_body([b.return_(Some(body.into_expression()))]),
                });
                Expression::FunctionExpression(function)
            }
            handler => handler,
        };
        b.runtime_some(
            if delegated { "delegated" } else { "event" },
            vec![
                Some(b.string(name)),
                Some(target),
                Some(handler),
                capture.then(|| b.boolean(true)),
                passive.map(|p| b.boolean(p)),
            ],
        )
    }

    /// Upstream `build_event_handler` of an `on:` directive, which re-dispatches the event to the
    /// component's own listeners when it has no handler.
    pub(super) fn directive_handler(
        &mut self,
        handler: Option<ExpressionIdentifier>,
        exempt: Exempt,
        lists: &mut Lists<'o>,
    ) -> Expression<'o> {
        if let Some(handler) = handler {
            return self.event_handler(handler, exempt, lists);
        }
        let b = self.b;
        self.host_or_bubbled_event = true;
        let call = b.member(b.member(b.id("$"), "bubble_event"), "call");
        let call = b.call(call, [b.this(), b.id("$$props"), b.id("$$arg")]);
        b.function_expression(None, b.parameters(["$$arg"]), [b.statement(call)], false)
    }

    fn global_event_target(&self, node: &str) -> Expression<'o> {
        let b = self.b;
        let target = b.member(
            b.id("$"),
            if node == "$.window" {
                "window"
            } else {
                "document"
            },
        );
        if node == "$.document.body" {
            b.member(target, "body")
        } else {
            target
        }
    }
}
