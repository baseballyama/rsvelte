use oxc_allocator::{CloneIn, GetAllocator, TakeIn};
use oxc_ast::ast::{BindingPattern, Expression, VariableDeclaration, VariableDeclarator};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::{GetSpan, Span};
use rsvelte_typescript_tree::node_span;

use super::{ScriptRewrite, should_proxy_read};
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::derived::{Created, callback, keeps_callee};
use crate::lower::javascript::into_without_typescript;
use crate::lower::names::Names;
use crate::lower::paths::{Destructure, Paths};

/// Lowers a `$state`, `$state.raw`, `$derived` or `$derived.by` declarator at any depth in
/// place; `false` when `d` is none of them.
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
    if !matches!(rune, "$state" | "$state.raw" | "$derived" | "$derived.by") {
        return false;
    }
    // What the value is decided on is the argument as written, before the rewrite reads it.
    let argument = argument.map(Expression::get_inner_expression);
    let proxy =
        rune == "$state" && argument.is_some_and(|a| should_proxy_read(rw.res, a, rw.client_dev()));
    let keeps = rune == "$derived" && keeps_callee(rw.res, argument, Created::Script(node_span(d)));
    let callee = rune_callee(d);
    let mut value = rune_argument(rw, d);
    if rune == "$derived" {
        rw.outside_async(|rw| rw.visit_expression(&mut value));
    } else {
        rw.visit_expression(&mut value);
    }
    walk_mut::walk_binding_pattern(rw, &mut d.id);
    let signal = (d.id.get_binding_identifier())
        .and_then(|identifier| identifier.symbol_id.get())
        .is_some_and(|symbol| rw.res.is_state_source(symbol, rw.accessors));
    let storage = RuneStorage {
        proxy,
        signal,
        keeps,
    };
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
        match rw.res.rune(init.get_inner_expression())? {
            ("$derived" | "$derived.by", _) => Some(false),
            ("$state" | "$state.raw", _) => Some(true),
            _ => None,
        }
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

/// Upstream's destructured `$state` or `$state.raw`: the value in a `temporary`, each array the
/// pattern holds in a derived on the client, then each name, a state where it is reassigned.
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
    let client = rw.target == Target::Client;
    let mut paths = Vec::new();
    {
        let hooks = Hooks {
            rw: &mut *rw,
            names,
            array: "$$array",
            out: &mut *out,
            derived: client,
            label: if d.id.is_array_pattern() {
                "[$state iterable]"
            } else {
                "[$state object]"
            },
        };
        let mut walker = Paths {
            b,
            hooks,
            reserved: Vec::new(),
        };
        walker.extract(&d.id, b.id(&temporary), false, &mut paths);
    }
    for path in paths {
        let binding = path.binding.clone_in_with_semantic_ids(b.allocator());
        let signal = (binding.symbol_id.get())
            .is_some_and(|symbol| rw.res.is_state_source(symbol, rw.accessors));
        // Upstream proxies each path, as none is a value `should_proxy` keeps.
        let storage = RuneStorage {
            proxy: rune == "$state",
            signal,
            keeps: false,
        };
        let value = if client {
            let label = Some(binding.name.as_str());
            rune_value(rw, rune, rune_callee(d), Some(path.value), storage, label)
        } else {
            path.value
        };
        let pattern = BindingPattern::BindingIdentifier(oxc_allocator::Box::new_in(binding, b));
        out.push(b.declarator(pattern, Some(value)));
    }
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
    /// `$state` makes a deep proxy of its value.
    pub proxy: bool,
    /// The client keeps the state in a signal, not as its plain value.
    pub signal: bool,
    /// `$derived(f())` may pass `f` itself.
    pub keeps: bool,
}

/// Upstream's value of `$state`, `$state.raw`, `$derived` or `$derived.by` where it declares a
/// variable or a class field; `value` is the argument, already rewritten, and `callee` where the
/// rune is named.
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
        "$state" | "$state.raw" if rw.target == Target::Client => {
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
        "$state" | "$state.raw" => value.unwrap_or_else(|| b.void0()),
        "$derived" => {
            let value = value.expect("validation keeps a derived's argument");
            let callback = b.arrow(b.parameters([]), value);
            let callback = if storage.keeps {
                crate::lower::builder::unthunk(callback)
            } else {
                callback
            };
            tag("tag", b.runtime("derived", [callback]))
        }
        _ => tag("tag", b.runtime("derived", value)),
    }
}

/// Upstream's destructured `$derived`: one derived of the whole value, unless it is a name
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
    let value = if rune == "$derived" && matches!(argument, Expression::Identifier(_)) {
        rw.expression(argument)
    } else {
        let name = names.generate("$$d");
        let value = if rune == "$derived" {
            rw.outside_async(|rw| rw.expression(argument))
        } else {
            rw.expression(argument)
        };
        let value = if rune == "$derived" {
            let created = Created::Script(node_span(d));
            callback(b, rw.res, Some(argument), value, created)
        } else {
            value
        };
        out.push(b.declarator(b.binding(&name), Some(b.runtime("derived", [value]))));
        read_derived(rw, &name)
    };
    let array = match rw.target {
        Target::Client => "$$array",
        Target::Server => "$$derived_array",
    };
    let mut paths = Vec::new();
    let mut walker = Paths {
        b,
        hooks: Hooks {
            rw,
            names,
            array,
            out,
            derived: true,
            label: if d.id.is_array_pattern() {
                "[$derived iterable]"
            } else {
                "[$derived object]"
            },
        },
        reserved: Vec::new(),
    };
    walker.extract(&d.id, value, false, &mut paths);
    let dev = rw.dev && rw.target == Target::Client;
    for path in paths {
        let binding = path.binding.clone_in_with_semantic_ids(b.allocator());
        let mut derived = b.runtime("derived", [b.thunk(path.value)]);
        if dev {
            derived = b.runtime("tag", [derived, b.string(&binding.name)]);
        }
        let pattern = BindingPattern::BindingIdentifier(oxc_allocator::Box::new_in(binding, b));
        out.push(b.declarator(pattern, Some(derived)));
    }
}

/// A destructured derived keeps each array in a derived of its own.
struct Hooks<'w, 'r, 'o> {
    rw: &'w mut ScriptRewrite<'r, 'o>,
    names: &'w Names<'w>,
    array: &'static str,
    out: &'w mut Vec<VariableDeclarator<'o>>,
    /// Each array is a derived; the server's destructured state keeps plain values.
    derived: bool,
    /// What a development build names each array's derived.
    label: &'static str,
}

impl<'a, 'o> Destructure<'a, 'o> for Hooks<'_, '_, 'o> {
    fn rewrite(&mut self, e: &'a Expression<'a>) -> Expression<'o> {
        self.rw.expression(e)
    }

    fn reads_props(&self, object: &Expression<'o>, key: &str) -> bool {
        self.rw.reads_rest_prop(object, key)
    }

    fn array_name(&mut self) -> String {
        self.names.generate(self.array)
    }

    fn array(&mut self, name: &str, value: Expression<'o>) -> Expression<'o> {
        let b = self.rw.b;
        if !self.derived {
            self.out.push(b.declarator(b.binding(name), Some(value)));
            return b.id(name);
        }
        let mut derived = b.runtime("derived", [b.arrow(b.parameters([]), value)]);
        if self.rw.dev && self.rw.target == Target::Client {
            derived = b.runtime("tag", [derived, b.string(self.label)]);
        }
        self.out.push(b.declarator(b.binding(name), Some(derived)));
        read_derived(self.rw, name)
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
