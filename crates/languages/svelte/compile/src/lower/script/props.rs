use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{
    AssignmentPattern, BindingIdentifier, BindingPattern, BindingProperty, BindingRestElement,
    Expression, PropertyKey, Statement, VariableDeclarator,
};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::SPAN;
use rsvelte_svelte_semantic::resolve::BindingKind;

use super::writes::is_prop_source;
use super::{ScriptRewrite, should_proxy_read};
use crate::lower::builder::Runtime;
use crate::lower::javascript::{is_simple_expression, prop_key};
use crate::lower::names::Names;
use crate::lower::{Builder, uses_slots};

/// Upstream server `$props` declaration: `$$slots` and `$$events` go beside the rest, and
/// `x = $bindable(d)` becomes `x = d`.
pub(super) fn server_props_pattern<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    pattern: &BindingPattern<'_>,
) -> BindingPattern<'o> {
    let b = rw.b;
    // A component that reads `$$slots` declares it, so the pattern takes another name.
    let slots = if uses_slots(rw.res) {
        "$$slots_"
    } else {
        "$$slots"
    };
    let hidden = || {
        [("$$slots", slots), ("$$events", "$$events")].map(|(key, name)| {
            BindingProperty::new(
                SPAN,
                PropertyKey::new_static_identifier(SPAN, key, b),
                b.binding(name),
                key == name,
                b,
            )
        })
    };
    let mut pattern = pattern.clone_in_with_semantic_ids(b.allocator());
    UnwrapBindable(rw).visit_binding_pattern(&mut pattern);
    match pattern {
        BindingPattern::ObjectPattern(mut object) if object.rest.is_some() => {
            object.properties.extend(hidden());
            BindingPattern::ObjectPattern(object)
        }
        BindingPattern::BindingIdentifier(mut name) => {
            // Upstream rests a new identifier of the name, which maps nowhere.
            name.span = SPAN;
            let rest = BindingRestElement::boxed(SPAN, BindingPattern::BindingIdentifier(name), b);
            BindingPattern::new_object_pattern(SPAN, b.vec(hidden()), Some(rest), b)
        }
        pattern => pattern,
    }
}

struct UnwrapBindable<'w, 'r, 'o>(&'w mut ScriptRewrite<'r, 'o>);

impl<'o> VisitMut<'o> for UnwrapBindable<'_, '_, 'o> {
    fn visit_assignment_pattern(&mut self, it: &mut AssignmentPattern<'o>) {
        if let Some(("$bindable", argument)) = self.0.res.rune(it.right.get_inner_expression()) {
            let argument = argument.map(|a| a.clone_in_with_semantic_ids(self.0.b.allocator()));
            it.right = argument.unwrap_or_else(|| self.0.b.void0());
        }
        walk_mut::walk_assignment_pattern(self, it);
    }

    fn visit_expression(&mut self, it: &mut Expression<'o>) {
        self.0.visit_expression(it);
    }
}

/// The fallback `$.prop` takes: a simple one as it is, any other as a function it calls lazily,
/// which `flags` then says.
fn prop_initial<'o>(
    b: &Builder<'o>,
    initializer: Expression<'o>,
    flags: &mut u32,
) -> Expression<'o> {
    if is_simple_expression(&initializer) {
        return initializer;
    }
    *flags |= 16; // PROPS_IS_LAZY_INITIAL
    match initializer {
        Expression::CallExpression(call)
            if call.arguments.is_empty() && matches!(call.callee, Expression::Identifier(_)) =>
        {
            call.unbox().callee
        }
        initializer => b.arrow(b.parameters([]), initializer),
    }
}

/// Upstream client `VariableDeclaration`, `$props` branch: only props that need a source get a
/// declaration (`$.prop(…)`); the rest are read as `$$props.x`, and a rest pattern is
/// `$.rest_props` without the names declared before it.
pub(super) fn lower_client_props<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    pattern: &BindingPattern<'_>,
    out: &mut Vec<VariableDeclarator<'o>>,
    hoisted: &mut Vec<Statement<'o>>,
    names: &Names<'_>,
) {
    let (b, res) = (rw.b, rw.res);
    let dev = rw.dev;
    // Upstream's `seen`: each key as its literal value, so a number key stays a number.
    let mut seen: Vec<Expression<'o>> = ["$$slots", "$$events", "$$legacy"]
        .map(|name| b.string(name))
        .into();
    if rw.accessors {
        seen.push(b.string("$$host"));
    }
    // Upstream declares the rest with the identifier as written.
    let mut rest_props = |target: &BindingIdentifier<'_>, seen: &[Expression<'o>]| {
        let exclude = names.unique("rest_excludes");
        let set = b.new_(
            b.id("Set"),
            [b.array(seen.iter().map(|key| key.clone_in(b.allocator())))],
        );
        hoisted.push(b.var(&exclude, set));
        let mut arguments = vec![b.id("$$props"), b.id(&exclude)];
        // A development build names the rest in its messages.
        if dev {
            arguments.push(b.string(&target.name));
        }
        let call = b.runtime("rest_props", arguments);
        b.declarator(b.binding_at(&target.name, target.span), Some(call))
    };
    let BindingPattern::ObjectPattern(object) = pattern else {
        let name = pattern
            .get_binding_identifier()
            .expect("validation refuses a `$props()` pattern of another shape");
        out.push(rest_props(name, &seen));
        return;
    };
    for property in &object.properties {
        // `props_invalid_pattern` refuses a computed key, so every key has a name here.
        let Some(key) = prop_key(b, &property.key) else {
            continue;
        };
        seen.push(key.clone_in(b.allocator()));
        let local = match &property.value {
            BindingPattern::AssignmentPattern(assignment) => &assignment.left,
            value => value,
        };
        let Some(local) = local.get_binding_identifier() else {
            continue;
        };
        let Some(symbol) = local.symbol_id.get() else {
            continue;
        };
        if !is_prop_source(res, rw.accessors, symbol) {
            continue;
        }
        let info = res.binding(symbol);
        let mut flags = 1 | 2; // PROPS_IS_IMMUTABLE | PROPS_IS_RUNES
        if info.kind == BindingKind::BindableProperty {
            flags |= 8;
        }
        if rw.accessors || res.reassigned(symbol) || res.mutations(symbol) > 0 {
            flags |= 4; // PROPS_IS_UPDATED
        }
        let initial = info.initial.map(|i| {
            let initializer = rw.expression(i);
            if info.kind == BindingKind::BindableProperty
                && should_proxy_read(res, i, rw.client_dev())
            {
                let proxy = b.runtime("proxy", [initializer]);
                if dev {
                    b.runtime("tag_proxy", [proxy, b.string(&local.name)])
                } else {
                    proxy
                }
            } else {
                initializer
            }
        });
        let argument = initial.map(|initializer| prop_initial(b, initializer, &mut flags));
        let mut arguments = vec![b.id("$$props"), key, b.number(f64::from(flags))];
        arguments.extend(argument);
        let mut declarator = b.declarator(
            b.binding_at(&local.name, local.span),
            Some(b.runtime("prop", arguments)),
        );
        declarator.span = oxc_span::GetSpan::span(property);
        out.push(declarator);
    }
    if let Some(rest) = &object.rest {
        let name = rest
            .argument
            .get_binding_identifier()
            .expect("validation refuses a nested `$props()` rest");
        out.push(rest_props(name, &seen));
    }
}
