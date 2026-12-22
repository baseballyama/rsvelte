//! DOM templates and reactive updates.

mod attributes;
mod binding_accessors;
mod blocks;
mod boundary;
mod children;
mod component;
mod const_tag;
mod custom_element;
mod directives;
mod dynamic_element;
mod elements;
mod events;
mod exports;
mod expressions;
mod fragments;
mod global_bindings;
mod lets;
mod markup_tag;
mod slot_element;
mod snippets;
mod special;
mod stores;
mod template;
mod template_chunk;
mod title;

use std::borrow::Cow;

use oxc_allocator::ArenaBox;
use oxc_ast::ast::{
    BindingIdentifier, Expression, FormalParameters, Statement, VariableDeclarationKind,
};
use oxc_semantic::{ScopeId, SymbolId};
use oxc_span::{SPAN, Span};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::analyze::Analysis;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, CompilerSyntaxTree};
use rsvelte_svelte_semantic::resolve::Resolution;
pub use rsvelte_svelte_syntax::names::PASSIVE_EVENTS;
use rsvelte_typescript_tree::{ExpressionIdentifier, Tree};
use rustc_hash::{FxHashMap, FxHashSet};

use super::attributes::lowercase;
use super::builder::{Runtime, export_default, import};
use super::names::Names;
use super::script::Read;
use super::{Builder, Prepared, props_id_declaration, takes_props, uses_slots};
use crate::input::{Renderer, Target};
use crate::render_plan::RenderPlan;

type R<T> = Result<T, Diagnostic>;

/// Upstream `normalize_attribute`.
#[must_use]
pub(super) fn normalize_attribute(name: &str) -> Cow<'_, str> {
    let lower = lowercase(name);
    rsvelte_markup_syntax::property_name(&lower).map_or(lower, Cow::Borrowed)
}

use binding_accessors::each_scopes;
use template::Template;

/// Per fragment: the template and the memoized expressions (`$0`, `$1`, …) of its render effect.
#[derive(Default)]
struct Frag<'o> {
    tpl: Template,
    memo: Memo<'o>,
}

/// Upstream's `Memoizer`: the memoized expressions of one render effect or one component's props.
#[derive(Default)]
struct Memo<'o> {
    entries: Vec<Memoized<'o>>,
    /// A component reads each value from a derived (`$.get($0)`), a render effect as a parameter.
    derived: bool,
}

struct Memoized<'o> {
    value: Expression<'o>,
    /// The template expression `value` was built from, which a derived's callback reads.
    source: Option<ExpressionIdentifier>,
    name: String,
}

impl<'o> Memo<'o> {
    const fn derived() -> Self {
        Self {
            entries: Vec::new(),
            derived: true,
        }
    }

    /// Upstream `Memoizer.apply` for an effect: the parameters of the callback that takes the
    /// values, and the array of thunks that compute them, which is absent when none is.
    fn into_effect(
        self,
        b: &Builder<'o>,
    ) -> (ArenaBox<'o, FormalParameters<'o>>, Option<Expression<'o>>) {
        let parameters = b.parameters(self.entries.iter().map(|m| m.name.as_str()));
        let thunks = (!self.entries.is_empty()).then(|| {
            b.array(
                self.entries
                    .into_iter()
                    .map(|m| b.arrow(b.parameters([]), m.value)),
            )
        });
        (parameters, thunks)
    }
}

#[derive(Default)]
struct Lists<'o> {
    /// Upstream `state.let_directives`, which open the fragment.
    lets: Vec<Statement<'o>>,
    /// Upstream `state.consts`, which follow them.
    consts: Vec<Statement<'o>>,
    initializer: Vec<Statement<'o>>,
    update: Vec<Statement<'o>>,
    after: Vec<Statement<'o>>,
}

/// How to reach the first node of a child list (upstream `process_children`'s `initial`).
#[derive(Clone)]
enum Prev {
    Call {
        method: &'static str,
        of: NodeVar,
        /// Reads the children of a `<template>`'s content.
        content: bool,
    },
    Identifier(NodeVar),
}

/// A template node's variable (upstream's `id`). A regular element's carries its tag name's span,
/// upstream's `name_loc`, so every read of it places comments where upstream's does.
#[derive(Clone)]
struct NodeVar {
    name: String,
    span: Span,
}

impl NodeVar {
    const fn new(name: String, span: Span) -> Self {
        Self { name, span }
    }

    fn bare(name: impl Into<String>) -> Self {
        Self::new(name.into(), SPAN)
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn id<'o>(&self, b: &Builder<'o>) -> Expression<'o> {
        b.id_at(&self.name, self.span)
    }

    /// `name = value`
    fn assign<'o>(&self, b: &Builder<'o>, value: Expression<'o>) -> Expression<'o> {
        b.assign_name_at(&self.name, self.span, value)
    }

    /// `var name = init;`
    fn declare<'o>(&self, b: &Builder<'o>, init: Expression<'o>) -> Statement<'o> {
        let declarator = b.declarator(b.binding_at(&self.name, self.span), Some(init));
        b.declaration(VariableDeclarationKind::Var, [declarator])
    }
}

struct ClientCompilationContext<'c, 'o> {
    b: &'c Builder<'o>,
    javascript: &'o Tree,
    compiler_syntax_tree: &'o CompilerSyntaxTree,
    source_text: &'o str,
    res: &'c Resolution,
    an: &'c Analysis,
    names: Names<'c>,
    hoisted: Vec<Statement<'o>>,
    templates: FxHashMap<(crate::render_plan::Namespace, u32, String), String>,
    events: Vec<String>,
    /// How the template's names in scope are read.
    reads: FxHashMap<SymbolId, Read>,
    each_index: FxHashMap<CompilerNodeIdentifier, String>,
    binding_groups: super::binding_groups::BindingGroups,
    /// The scopes whose names a `bind:this` passes to its accessors; see [`each_scopes`].
    each_scopes: FxHashSet<ScopeId>,
    /// Where a name of a tree this lowering built resolves when it is evaluated: the innermost
    /// `{#each}` or snippet scope.
    scope: ScopeId,
    plan: &'c RenderPlan,
    identity: &'c crate::OutputIdentity,
    component_name: String,
    custom_element: Option<&'c super::custom_element::CustomElement>,
    /// The client's own reasons for the `$$props` parameter, which [`takes_props`] leaves out:
    /// a `$host` read or a bubbled `on:` event.
    host_or_bubbled_event: bool,
    /// The snippets the block being lowered declares (upstream `state.snippets`).
    snippets: Vec<Statement<'o>>,
    /// Top-level snippets that read only module-level names, declared after the imports.
    module_snippets: Vec<Statement<'o>>,
    /// The other top-level snippets, declared before the instance script.
    instance_snippets: Vec<Statement<'o>>,
    hoistable: &'c FxHashSet<SymbolId>,
    /// The snippets a component holds, read as the outer name each shadows.
    shadows: FxHashMap<SymbolId, SymbolId>,
    /// The store subscriptions (`$name`), in the order upstream declares them.
    stores: &'c [String],
    /// The `{#each}` items of a store's collection, with the subscription a mutation of each
    /// invalidates.
    invalidates: FxHashMap<SymbolId, &'o str>,
    /// Whether the nearest each block iterates a store, which a binding inside it marks.
    in_store_each: bool,
    development: crate::Development,
    tracker: &'c super::dev::Tracker<'c>,
}

pub(super) fn lower_prepared<'c, 'o>(
    facts: super::LoweringFacts<'c, 'o>,
    prepared: Prepared<'c, 'o>,
    b: &Builder<'o>,
    tracker: &super::dev::Tracker<'_>,
) -> R<Vec<Statement<'o>>> {
    let super::LoweringFacts {
        input,
        res,
        an,
        plan,
        identity,
        ..
    } = facts;
    let Prepared {
        names,
        each_index,
        binding_groups,
        module,
        hoisted,
        instance,
        exports,
        custom_element,
        component_name,
        props_id,
    } = prepared;
    let mut context = ClientCompilationContext {
        b,
        javascript: input.component.javascript,
        compiler_syntax_tree: input.component.compiler_syntax_tree,
        source_text: input.component.source_text,
        res,
        an,
        names,
        hoisted,
        templates: FxHashMap::default(),
        events: Vec::new(),
        reads: FxHashMap::default(),
        each_index,
        binding_groups,
        each_scopes: each_scopes(input.component.compiler_syntax_tree, res),
        scope: res.instance_scope(),
        plan,
        identity,
        component_name,
        custom_element,
        host_or_bubbled_event: res.unresolved_names().any(|name| name == "$host"),
        snippets: Vec::new(),
        module_snippets: Vec::new(),
        instance_snippets: Vec::new(),
        hoistable: &facts.validated.hoistable,
        shadows: super::snippets::component_child_shadows(input, res),
        stores: &facts.validated.stores,
        invalidates: FxHashMap::default(),
        in_store_each: false,
        development: facts.development,
        tracker,
    };
    let template = context.fragment(input.component.compiler_syntax_tree.root)?;

    let stylesheet = super::embedded_stylesheet(b, &facts, Target::Client);
    let mut returned = context.export_properties(&exports);
    returned.extend(context.custom_element_exports());
    let func = context.component_function(
        instance,
        super::script::instance_span(input.component),
        template,
        returned,
        stylesheet.is_some(),
        props_id,
    );
    let func = super::script::with_prologue(b, func, input.component);
    let registration = context.custom_element_registration(&exports);
    let development = facts.development;
    let hot = development.hmr.then(|| context.hot_replacement());

    let mut program = side_effect_imports(b, input.renderer, tracker.tracing.get());
    if development.dev {
        program.push(super::dev::filename(
            b,
            &context.component_name,
            input.component.filename,
        ));
    }
    let runtime = import(b, Some("$"), Target::Client.runtime());
    // Upstream lists `[...module, $, ...hoisted]` and moves every import to the top in that order.
    let (imports, rest): (Vec<_>, Vec<_>) = module
        .into_iter()
        .chain([runtime])
        .chain(std::mem::take(&mut context.hoisted))
        .partition(|statement| matches!(statement, Statement::ImportDeclaration(_)));
    program.extend(imports);
    program.append(&mut context.module_snippets);
    program.extend(rest);
    program.extend(stylesheet);
    if development.hmr {
        program.push(func);
        program.extend(hot);
        program.push(b.export_default(b.id(&context.component_name)));
    } else {
        program.push(export_default(b, func));
    }
    if !context.events.is_empty() {
        let names = b.array(context.events.iter().map(|e| b.string(e)));
        program.push(b.statement(b.runtime("delegate", [names])));
    }
    program.extend(registration);
    Ok(program)
}

/// The modules a client component imports for what they set up: the DOM's operations, the
/// version it discloses, and tracing where `$inspect.trace` asks for it.
fn side_effect_imports<'o>(
    b: &Builder<'o>,
    renderer: Renderer,
    tracing: bool,
) -> Vec<Statement<'o>> {
    let mut imports = Vec::new();
    match renderer {
        Renderer::Dom => imports.push(import(b, None, "svelte/internal/init-operations")),
    }
    imports.push(import(b, None, "svelte/internal/disclose-version"));
    if tracing {
        imports.push(import(b, None, "svelte/internal/flags/tracing"));
    }
    imports
}

/// One statement, or a block of several, as upstream pushes `statements` to an initializer.
pub(super) fn single_or_block<'o>(
    b: &Builder<'o>,
    mut statements: Vec<Statement<'o>>,
) -> Statement<'o> {
    if statements.len() == 1 {
        statements.pop().expect("one statement")
    } else {
        b.block(statements)
    }
}

struct Walk {
    prev: Prev,
    skipped: u32,
}

impl Walk {
    /// The node a static element would be visited with (upstream passes the parent's state).
    fn prev_name(&self) -> NodeVar {
        match &self.prev {
            Prev::Identifier(n) => n.clone(),
            Prev::Call { of, .. } => of.clone(),
        }
    }
}

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `locator`: the line, from 1, and the column, in UTF-16 code units, of `offset`.
    fn locate(&self, offset: u32) -> (u32, u32) {
        self.tracker.locate(offset)
    }

    /// A development build's `[line, column]` of `offset`, after the component's file when
    /// `with_file`, which the runtime reports a node by.
    fn location(&self, offset: u32, with_file: bool) -> Option<Expression<'o>> {
        if !self.development.dev {
            return None;
        }
        let b = self.b;
        let (line, column) = self.locate(offset);
        let file = with_file.then(|| super::dev::file_of(b, &self.component_name));
        let position = [b.number(f64::from(line)), b.number(f64::from(column))];
        Some(b.array(file.into_iter().chain(position)))
    }

    /// Upstream `add_svelte_meta`: a development build runs a block, render tag or component
    /// through `$.add_svelte_meta`, which records where it is in the source for the runtime's
    /// component stack.
    fn svelte_meta(
        &self,
        call: Expression<'o>,
        start: u32,
        kind: &str,
        detail: Option<(&str, &str)>,
    ) -> Statement<'o> {
        let b = self.b;
        if !self.development.dev {
            return b.statement(call);
        }
        let (line, column) = self.locate(start);
        let mut arguments = vec![
            b.arrow(b.parameters([]), call),
            b.string(kind),
            b.id(&self.component_name),
            b.number(f64::from(line)),
            b.number(f64::from(column)),
        ];
        if let Some((key, value)) = detail {
            arguments.push(b.object([b.init(key, b.string(value))]));
        }
        b.statement(b.runtime("add_svelte_meta", arguments))
    }

    /// `if (import.meta.hot) { … }`: the component is wrapped so that the next version of its
    /// module replaces it in place, and that version's styles replace its own.
    fn hot_replacement(&self) -> Statement<'o> {
        let b = self.b;
        let name = self.component_name.as_str();
        let hot = || b.member(Expression::new_import_meta(SPAN, b), "hot");
        // Vite passes no module when the updated one fails to load.
        let missing = b.unary(oxc_ast::ast::UnaryOperator::LogicalNot, b.id("module"));
        let mut accept = vec![b.if_(missing, b.return_(None), None)];
        if let Some(hash) = &self.identity.stylesheet_hash {
            accept.push(b.statement(b.runtime("cleanup_styles", [b.string(hash)])));
        }
        let replacement = b.computed(b.id(name), b.member(b.id("$"), "HMR"));
        let update = b.call(
            b.member(replacement, "update"),
            [b.member(b.id("module"), "default")],
        );
        accept.push(b.statement(update));
        let accept = b.arrow_block(b.parameters(["module"]), accept, false);
        let body = b.block([
            b.statement(b.assign_name(name, b.runtime("hmr", [b.id(name)]))),
            b.statement(b.call(b.member(hot(), "accept"), [accept])),
        ]);
        b.if_(hot(), body, None)
    }

    /// What upstream names a regular element's variable after, and where it reads it:
    /// `element.name` and `element.name_loc`.
    fn element_name(&self, tag: rsvelte_kernel::source::positions::Span) -> (&str, Span) {
        let location = Span::new(tag.start_offset, tag.end_offset);
        (tag.text(self.source_text), location)
    }

    /// The component's function; its body holds the instance script's statements and stands
    /// where the script does, `instance_span`.
    fn component_function(
        &mut self,
        instance: Vec<Statement<'o>>,
        instance_span: Span,
        template: Vec<Statement<'o>>,
        exports: Vec<oxc_ast::ast::ObjectPropertyKind<'o>>,
        stylesheet: bool,
        props_id: Option<&BindingIdentifier<'_>>,
    ) -> Statement<'o> {
        let b = self.b;
        let dev = self.development.dev;
        let mut exports = exports;
        if dev {
            exports.insert(0, b.spread_property(b.runtime("legacy_api", [])));
        }
        let has_exports = !exports.is_empty();
        let needs_context = dev || self.an.needs_context || has_exports;
        let mut body = Vec::new();
        if needs_context {
            let mut arguments = vec![b.id("$$props"), b.boolean(true)];
            if dev {
                arguments.push(b.id(&self.component_name));
            }
            body.push(b.statement(b.runtime("push", arguments)));
        }
        if stylesheet {
            body.push(b.statement(b.runtime("append_styles", [b.id("$$anchor"), b.id("$$css")])));
        }
        if self.tracker.mutation_validation.get() {
            let validator = b.runtime("create_ownership_validator", [b.id("$$props")]);
            body.push(b.var("$$ownership_validator", validator));
        }
        let stores = self.store_setup();
        let cleanup = !stores.is_empty();
        body.extend(stores);
        for group in &self.binding_groups.names {
            body.push(b.const_(group, b.array([])));
        }
        body.append(&mut self.instance_snippets);
        body.extend(instance);
        if has_exports {
            body.push(b.var("$$exports", b.object(exports)));
        }
        body.extend(template);
        if needs_context {
            if has_exports && cleanup {
                body.push(b.var("$$pop", b.runtime("pop", [b.id("$$exports")])));
            } else if has_exports {
                body.push(b.return_(Some(b.runtime("pop", [b.id("$$exports")]))));
            } else {
                body.push(b.statement(b.runtime("pop", [])));
            }
        }
        if cleanup {
            body.push(b.statement(b.call(b.id("$$cleanup"), [])));
            if has_exports {
                body.push(b.return_(Some(b.id("$$pop"))));
            }
        }
        if uses_slots(self.res) {
            let slots = b.runtime("sanitize_slots", [b.id("$$props")]);
            body.insert(0, b.const_("$$slots", slots));
        }
        if dev {
            let target = Expression::new_new_target(SPAN, b);
            body.insert(0, b.statement(b.runtime("check_target", [target])));
        }
        if let Some(id) = props_id {
            body.insert(0, props_id_declaration(b, id, b.runtime("props_id", [])));
        }
        let mut parameters = vec!["$$anchor"];
        if needs_context
            || takes_props(self.an, self.res, has_exports, self.compiler_syntax_tree)
            || self.host_or_bubbled_event
        {
            parameters.push("$$props");
        }
        let parameters = b.parameters(parameters);
        b.function_declaration_at(instance_span, &self.component_name, parameters, body, false)
    }
}
