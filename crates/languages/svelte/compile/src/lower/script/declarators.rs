use oxc_allocator::{CloneIn, GetAllocator, TakeIn};
use oxc_ast::ast::{BindingPattern, Expression, VariableDeclaration, VariableDeclarator};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::{GetSpan, Span};
use rsvelte_svelte_semantic::resolve::{
    derives_expression, is_derived_rune, is_state_rune, proxies,
};

use super::{ScriptRewrite, should_proxy_read};
use crate::input::Target;
use crate::lower::Builder;
use crate::lower::async_arrow::{Body, async_arrow, awaits};
use crate::lower::builder::Runtime;
use crate::lower::javascript::into_without_typescript;
use crate::lower::names::Names;
use crate::lower::paths::{Destructure, Path, Paths, Temporary};

/// Lowers a declarator of a state or a derived rune at any depth in place; `false` when `d` is none
/// of them.
pub(super) fn lower_value_declarator<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    d: &mut VariableDeclarator<'o>,
) -> bool {
    let Some(init) = &d.init else {
        return false;
    };
    // Upstream erases types before it reads a rune: `$derived(x) as T` is `$derived(x)`.
    let Some((rune, argument)) = rw.res.rune(init.get_inner_expression()) else {
        return false;
    };
    // Upstream's server declares these as their argument, which is what the server reads anyway
    // (for `$inspect(x).with(f)`, the inspector `f`);
    // its `$state.snapshot` (an alias, not a copy) and `$effect.pending` (`undefined`, not `0`)
    // there are bugs this port does not repeat.
    if rw.target == Target::Server
        && matches!(rune, "$state.eager" | "$host" | "$inspect().with")
        && d.id.is_binding_identifier()
    {
        let mut value = rune_argument(rw, d);
        rw.visit_expression(&mut value);
        d.init = Some(value);
        return true;
    }
    if !is_state_rune(rune) && !is_derived_rune(rune) {
        return false;
    }
    // What the value is decided on is the argument as written, before the rewrite reads it.
    let argument = argument.map(Expression::get_inner_expression);
    let compared = rw.client_dev() && is_state_rune(rune);
    let proxy = proxies(rune) && argument.is_some_and(|a| should_proxy_read(rw.res, a, compared));
    let callee = rune_callee(d);
    let mut value = rune_argument(rw, d);
    if derives_expression(rune) {
        rw.outside_async(|rw| rw.visit_expression(&mut value));
    } else {
        rw.visit_expression(&mut value);
    }
    walk_mut::walk_binding_pattern(rw, &mut d.id);
    let signal = (d.id.get_binding_identifier())
        .and_then(|identifier| identifier.symbol_id.get())
        .is_some_and(|symbol| rw.res.is_state_source(symbol, rw.accessors));
    let storage = RuneStorage { proxy, signal };
    let label = d.id.get_binding_identifier().map(|id| id.name.as_str());
    d.init = Some(rune_value(rw, rune, callee, Some(value), storage, label));
    true
}

/// A declaration in a script's function that destructures a `$state` or `$derived`, split as at
/// the top level; `false` when it destructures none.
pub(super) fn lower_destructured_declaration<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    it: &mut VariableDeclaration<'o>,
) -> bool {
    let destructured = |d: &VariableDeclarator<'_>| {
        if d.id.is_binding_identifier() {
            return None;
        }
        let init = d.init.as_ref()?;
        let (rune, _) = rw.res.rune(init.get_inner_expression())?;
        (is_state_rune(rune) || is_derived_rune(rune)).then(|| is_state_rune(rune))
    };
    let Some(names) = rw.names else {
        return false;
    };
    if !it.declarations.iter().any(|d| destructured(d).is_some()) {
        return false;
    }
    let b = rw.b;
    let declarations = it.declarations.take_in(b);
    let mut out = Vec::with_capacity(declarations.len());
    for mut d in declarations {
        match destructured(&d) {
            Some(true) => lower_destructured_state(rw, &d, &mut out, names),
            Some(false) => lower_destructured_derived(rw, &d, &mut out, names),
            None => {
                rw.visit_variable_declarator(&mut d);
                out.push(d);
            }
        }
    }
    it.declarations = oxc_allocator::Vec::from_iter_in(out, b);
    true
}

/// Upstream's destructured state rune: the value in a `temporary`, then each name, a state where
/// it is reassigned, with what the pattern needs declared between them.
pub(super) fn lower_destructured_state<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    d: &VariableDeclarator<'_>,
    out: &mut Vec<VariableDeclarator<'o>>,
    names: &Names<'_>,
) {
    let b = rw.b;
    let init = d.init.as_ref().expect("a rune initialises the declarator");
    let Some((rune, argument)) = rw.res.rune(init.get_inner_expression()) else {
        unreachable!("the caller found the rune")
    };
    let temporary = names.generate("tmp");
    let value = argument.map_or_else(
        || b.void0(),
        |argument| rw.expression(argument.get_inner_expression()),
    );
    out.push(b.declarator(b.binding(&temporary), Some(value)));
    let hooks = StatePaths {
        rw,
        names,
        out,
        rune,
        callee: rune_callee(d),
    };
    Paths::new(b, hooks).extract(&d.id, b.id(&temporary));
}

struct StatePaths<'w, 'r, 'o> {
    rw: &'w mut ScriptRewrite<'r, 'o>,
    names: &'w Names<'w>,
    out: &'w mut Vec<VariableDeclarator<'o>>,
    rune: &'static str,
    callee: Span,
}

impl<'a, 'o> Destructure<'a, 'o> for StatePaths<'_, '_, 'o> {
    const IN_ORDER: bool = true;

    fn rewrite(&mut self, e: &'a Expression<'a>) -> Expression<'o> {
        self.rw.expression(e)
    }

    fn reads_props(&self, object: &Expression<'o>, key: &str) -> bool {
        self.rw.reads_rest_prop(object, key)
    }

    fn temporary_name(&mut self, kind: Temporary) -> String {
        self.names.generate(match kind {
            Temporary::Array => "$$array",
            Temporary::Object => "$$object",
        })
    }

    fn temporary(&mut self, name: &str, value: Expression<'o>) -> Expression<'o> {
        let b = self.rw.b;
        self.out.push(b.declarator(b.binding(name), Some(value)));
        b.id(name)
    }

    fn path(&mut self, path: Path<'a, 'o>) {
        let b = self.rw.b;
        let binding = path.binding.clone_in_with_semantic_ids(b.allocator());
        let value = if self.rw.target == Target::Client {
            // Upstream proxies each path, as none is a value `should_proxy` keeps.
            let storage = RuneStorage {
                proxy: proxies(self.rune),
                signal: (binding.symbol_id.get())
                    .is_some_and(|symbol| self.rw.res.is_state_source(symbol, self.rw.accessors)),
            };
            let label = Some(binding.name.as_str());
            rune_value(
                self.rw,
                self.rune,
                self.callee,
                Some(path.value),
                storage,
                label,
            )
        } else {
            path.value
        };
        let pattern = BindingPattern::BindingIdentifier(oxc_allocator::Box::new_in(binding, b));
        self.out.push(b.declarator(pattern, Some(value)));
    }
}

/// `$.derived(() => value)`. Never `$.derived(f)` for `f()`: a derived calls its callback later,
/// when `f` may hold another function, as an import does once its module reassigns it.
fn derived_of<'o>(b: &Builder<'o>, value: Expression<'o>) -> Expression<'o> {
    b.runtime("derived", [b.arrow(b.parameters([]), value)])
}

/// `await $.async_derived(async () => value)`: a derived whose value the code after it waits for;
/// `callee` is where the rune is named, and `label` what a development build calls it.
fn async_derived<'o>(
    rw: &ScriptRewrite<'_, 'o>,
    callee: Span,
    value: Expression<'o>,
    label: Option<&str>,
) -> Expression<'o> {
    let b = rw.b;
    let value = async_arrow(b, b.parameters([]), Body::Expression(value));
    let mut arguments = vec![Some(value)];
    if let (Some(label), Some(tracker)) = (label.filter(|_| rw.client_dev()), rw.tracker) {
        arguments.push(Some(b.string(label)));
        if !rw.ignored(callee, "await_waterfall") {
            arguments.push(Some(b.string(&tracker.locate_node(callee.start))));
        }
    }
    let derived = b.runtime_some("async_derived", arguments);
    Expression::new_await_expression(oxc_span::SPAN, derived, b)
}

/// Where the rune call that initialises `d` names its rune.
fn rune_callee(d: &VariableDeclarator<'_>) -> Span {
    match d.init.as_ref().map(Expression::get_inner_expression) {
        Some(Expression::CallExpression(call)) => call.callee.span(),
        _ => unreachable!("a rune is a call"),
    }
}

/// The rune call's argument, taken from `d`, or `undefined`; upstream erases its types too, so
/// `$derived(x as T)` may keep `x`.
fn rune_argument<'o>(rw: &ScriptRewrite<'_, 'o>, d: &mut VariableDeclarator<'o>) -> Expression<'o> {
    let b = rw.b;
    let Some(Expression::CallExpression(mut call)) = d.init.take().map(into_without_typescript)
    else {
        unreachable!("a rune is a call")
    };
    call.arguments.first_mut().map_or_else(
        || b.void0(),
        |argument| into_without_typescript(argument.take_in(b).into_expression()),
    )
}

/// How a declaration lowers its state or derived rune.
#[derive(Clone, Copy)]
pub(super) struct RuneStorage {
    /// The client makes a deep proxy of the value.
    pub proxy: bool,
    /// The client keeps the state in a signal, not as its plain value.
    pub signal: bool,
}

/// Upstream's value of a state or a derived rune where it declares a variable or a class field;
/// `value` is the argument, already rewritten, and `callee` where the rune is named.
pub(super) fn rune_value<'o>(
    rw: &ScriptRewrite<'_, 'o>,
    rune: &str,
    callee: Span,
    value: Option<Expression<'o>>,
    storage: RuneStorage,
    label: Option<&str>,
) -> Expression<'o> {
    let b = rw.b;
    // A development build names each signal and proxy after what it declares.
    let label = label.filter(|_| rw.dev && rw.target == Target::Client);
    let tag = |method: &str, value: Expression<'o>| match label {
        Some(label) => b.runtime(method, [value, b.string(label)]),
        None => value,
    };
    match rune {
        rune if is_state_rune(rune) && rw.target == Target::Client => {
            let value = if storage.proxy {
                value.map(|v| {
                    let proxy = b.runtime("proxy", [v]);
                    if storage.signal {
                        proxy
                    } else {
                        tag("tag_proxy", proxy)
                    }
                })
            } else {
                value
            };
            match value {
                Some(value) if !storage.signal => value,
                value => tag("tag", b.runtime_at("state", callee, value)),
            }
        }
        rune if is_state_rune(rune) => value.unwrap_or_else(|| b.void0()),
        rune if derives_expression(rune) => {
            let mut value = value.expect("validation keeps a derived's argument");
            if storage.proxy && rw.target == Target::Client {
                value = b.runtime("proxy", [value]);
            }
            if rw.experimental_async && awaits(&value) {
                return async_derived(rw, callee, value, label);
            }
            tag("tag", derived_of(b, value))
        }
        _ => tag("tag", b.runtime("derived", value)),
    }
}

/// Upstream's destructured derived rune: one derived of the whole value, unless it is a name
/// `$derived` reads, then a derived of each array the pattern holds, then one of each name.
pub(super) fn lower_destructured_derived<'o>(
    rw: &mut ScriptRewrite<'_, 'o>,
    d: &VariableDeclarator<'_>,
    out: &mut Vec<VariableDeclarator<'o>>,
    names: &Names<'_>,
) {
    let b = rw.b;
    let init = d.init.as_ref().expect("a rune initialises the declarator");
    let Some((rune, argument)) = rw.res.rune(init.get_inner_expression()) else {
        unreachable!("the caller found the rune")
    };
    let argument = argument
        .expect("validation keeps a destructured derived's argument")
        .get_inner_expression();
    // What a development build calls the deriveds the pattern needs.
    let label = if d.id.is_array_pattern() {
        "[$derived iterable]"
    } else {
        "[$derived object]"
    };
    let value = if derives_expression(rune) && matches!(argument, Expression::Identifier(_)) {
        rw.expression(argument)
    } else {
        let name = names.generate("$$d");
        let value = if derives_expression(rune) {
            rw.outside_async(|rw| rw.expression(argument))
        } else {
            rw.expression(argument)
        };
        let derived = if rw.experimental_async && derives_expression(rune) && awaits(&value) {
            async_derived(rw, rune_callee(d), value, Some(label))
        } else if derives_expression(rune) {
            derived_of(b, value)
        } else {
            b.runtime("derived", [value])
        };
        out.push(b.declarator(b.binding(&name), Some(derived)));
        read_derived(rw, &name)
    };
    let array = match rw.target {
        Target::Client => "$$array",
        Target::Server => "$$derived_array",
    };
    let mut paths = Vec::new();
    let hooks = DerivedPaths {
        rw: &mut *rw,
        names,
        array,
        out: &mut *out,
        paths: &mut paths,
        label,
    };
    Paths::new(b, hooks).extract(&d.id, value);
    let client = rw.target == Target::Client;
    for path in paths {
        let binding = path.binding.clone_in_with_semantic_ids(b.allocator());
        let mut value = path.value;
        if client && rune == "$derived.deep" {
            value = b.runtime("proxy", [value]);
        }
        let mut derived = derived_of(b, value);
        if rw.dev && client {
            derived = b.runtime("tag", [derived, b.string(&binding.name)]);
        }
        let pattern = BindingPattern::BindingIdentifier(oxc_allocator::Box::new_in(binding, b));
        out.push(b.declarator(pattern, Some(derived)));
    }
}

/// A destructured derived declares a derived of each array before those of the names, so an
/// object pattern repeats its default value: upstream cannot move one that may read a name.
struct DerivedPaths<'w, 'r, 'a, 'o> {
    rw: &'w mut ScriptRewrite<'r, 'o>,
    names: &'w Names<'w>,
    array: &'static str,
    out: &'w mut Vec<VariableDeclarator<'o>>,
    paths: &'w mut Vec<Path<'a, 'o>>,
    /// What a development build names each array's derived.
    label: &'static str,
}

impl<'a, 'o> Destructure<'a, 'o> for DerivedPaths<'_, '_, 'a, 'o> {
    const IN_ORDER: bool = false;

    fn rewrite(&mut self, e: &'a Expression<'a>) -> Expression<'o> {
        self.rw.expression(e)
    }

    fn reads_props(&self, object: &Expression<'o>, key: &str) -> bool {
        self.rw.reads_rest_prop(object, key)
    }

    fn temporary_name(&mut self, _: Temporary) -> String {
        self.names.generate(self.array)
    }

    fn temporary(&mut self, name: &str, value: Expression<'o>) -> Expression<'o> {
        let b = self.rw.b;
        let mut derived = derived_of(b, value);
        if self.rw.dev && self.rw.target == Target::Client {
            derived = b.runtime("tag", [derived, b.string(self.label)]);
        }
        self.out.push(b.declarator(b.binding(name), Some(derived)));
        read_derived(self.rw, name)
    }

    fn path(&mut self, path: Path<'a, 'o>) {
        self.paths.push(path);
    }
}

/// How the script reads a derived this lowering declares.
fn read_derived<'o>(rw: &ScriptRewrite<'_, 'o>, name: &str) -> Expression<'o> {
    let b = rw.b;
    match rw.target {
        Target::Client => b.runtime("get", [b.id(name)]),
        Target::Server => b.call(b.id(name), []),
    }
}
