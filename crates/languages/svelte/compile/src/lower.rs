//! Lowering: from a component's HIR and its analysis to an output oxc tree.
//!
//! One meaning, one implementation (P2): whitespace cleaning, rune rewriting, text escaping and
//! name generation are shared; only the parts where the targets really differ (DOM building on
//! the client, string pushing on the server) live in `client` and `server`.

mod async_arrow;
mod attributes;
mod binding_groups;
mod bindings;
mod blockers;
mod builder;
mod class_fields;
mod client;
mod component;
mod custom_element;
mod debug_tag;
mod derived;
mod dev;
mod global_binding_table;
mod javascript;
mod lets;
mod module;
mod names;
mod paths;
mod prepare;
mod rest_reads;
mod script;
mod server;
mod shorthand_names;
mod slot_element;
mod snippets;
mod stores;
mod suspension;
#[cfg(test)]
mod tests;
mod unsupported_syntax;
mod validation;

pub use attributes::{DOM_BOOLEAN_ATTRIBUTES, is_boolean_attribute};
pub(crate) use builder::Builder;
pub use client::PASSIVE_EVENTS;
pub(crate) use module::lower_module;
use oxc_allocator::Allocator;
use oxc_ast::ast::{BindingIdentifier, Expression, Program, Statement, VariableDeclarationKind};
use oxc_ast_visit::VisitMut;
use oxc_span::{SPAN, SourceType};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::analyze::Analysis;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, CompilerSyntaxTree};
use rsvelte_svelte_semantic::resolve::Resolution;
pub(crate) use rsvelte_svelte_syntax::svelte_diagnostics::error;
use rustc_hash::FxHashMap;
pub use script::is_expression_async;
pub use validation::{CompileErrors, Erasure};
pub(crate) use validation::{
    TYPESCRIPT_FEATURE, Unit, Validation, mode_independent_errors, raised_in_parse, rune_error,
    validate, validate_erased, validate_unit,
};

use crate::input::{CompileInput, Target};
use crate::render_plan::RenderPlan;

/// A lowered module, and the directives upstream's printer prints bare in it.
#[derive(Debug)]
pub struct Output<'o> {
    pub program: Program<'o>,
    pub directives: rsvelte_typescript_compile::print::Directives<'o>,
}

impl<'o> Output<'o> {
    /// How upstream's printer lays the module out.
    #[must_use]
    pub const fn layout(&self) -> rsvelte_typescript_compile::print::Layout<'o> {
        rsvelte_typescript_compile::print::Layout::Esrap(self.directives)
    }
}

/// `plan` must be built from this input and its whitespace option.
///
/// # Errors
/// Returns the first diagnostic from validation or target lowering.
pub fn lower_with_plan<'o>(
    input: &CompileInput<'o>,
    res: &Resolution,
    an: &Analysis,
    target: Target,
    plan: &RenderPlan,
    allocator: &'o Allocator,
) -> Result<Output<'o>, Diagnostic> {
    let validated = validate(input, res, false).map_err(|rejection| rejection.diagnostic)?;
    let identity = crate::OutputIdentity::build(&input.component);
    let stylesheet = if validated.embeds_stylesheet(target) {
        crate::stylesheet::scoped_stylesheet_with_mode(
            &input.component,
            an,
            &identity,
            rsvelte_stylesheet_compile::scope::RenderMode::Minify,
        )
    } else {
        None
    };
    lower_with_facts(
        LoweringFacts {
            input,
            res,
            an,
            plan,
            identity: &identity,
            validated: &validated,
            stylesheet: stylesheet.as_deref(),
            development: crate::Development::default(),
            ignores: &rsvelte_svelte_semantic::warnings::Ignores::default(),
        },
        target,
        allocator,
    )
}

/// The module of one target, in `allocator`; its spans index the component's text.
pub(crate) fn lower_with_facts<'o>(
    facts: LoweringFacts<'_, 'o>,
    target: Target,
    allocator: &'o Allocator,
) -> Result<Output<'o>, Diagnostic> {
    let b = Builder::new(allocator);
    let component = &facts.input.component;
    let tracker = dev::Tracker::new(component.source_text, component.filename, facts.ignores);
    let (prepared, removed) = prepare::prepare(facts, target, &b, &tracker)?;
    let body = match target {
        Target::Client => client::lower_prepared(facts, prepared, &b, &tracker),
        Target::Server if facts.input.renderer.module().is_some() => {
            Ok(server::empty(&b, &prepared.component_name))
        }
        Target::Server => server::lower_prepared(facts, prepared, &b, &tracker),
    }?;
    let component = &facts.input.component;
    // Every comment of the component, the scripts' and the template's; the printer places them
    // by position.
    let scripts = component
        .programs()
        .map(|p| component.javascript.get_program(p));
    let comments = scripts
        .flat_map(|p| p.comments.iter())
        .chain(component.javascript.comments())
        .filter(|comment| script::outside(&removed, comment.span))
        .cloned();
    let mut program = Program::new(
        SPAN,
        SourceType::mjs(),
        component.source_text,
        b.vec(comments),
        None,
        [],
        b.vec(body),
        &b,
    );
    // Upstream erases a TypeScript component's types before it analyzes it; the output keeps
    // the input's nodes, so they are erased once here.
    let typescript = component
        .module
        .into_iter()
        .chain(component.instance)
        .any(|p| {
            component
                .javascript
                .get_program(p)
                .source_type
                .is_typescript()
        });
    if typescript {
        rsvelte_typescript_compile::strip::Strip::new(allocator).visit_program(&mut program);
    }
    if let Some(mut unlocate) = shorthand_names::Unlocate::of(component) {
        unlocate.visit_program(&mut program);
    }
    Ok(Output {
        program,
        directives: b.directives(),
    })
}

#[derive(Clone, Copy)]
pub(crate) struct LoweringFacts<'context, 'source> {
    pub input: &'context CompileInput<'source>,
    pub res: &'context Resolution,
    pub an: &'context Analysis,
    pub plan: &'context RenderPlan,
    pub identity: &'context crate::OutputIdentity,
    pub validated: &'context Validation,
    pub stylesheet: Option<&'context str>,
    pub development: crate::Development,
    pub ignores: &'context rsvelte_svelte_semantic::warnings::Ignores,
}

/// Upstream's `const $$css = { hash, code }`, when `target`'s module adds the stylesheet itself.
fn embedded_stylesheet<'o>(
    b: &Builder<'o>,
    facts: &LoweringFacts<'_, 'o>,
    target: Target,
) -> Option<Statement<'o>> {
    let code = facts
        .stylesheet
        .filter(|_| facts.validated.embeds_stylesheet(target))?;
    // A component has a stylesheet hash exactly when it has a stylesheet.
    let hash = facts.identity.stylesheet_hash.as_deref()?;
    let hash = b.init("hash", b.string(hash));
    Some(b.const_("$$css", b.object([hash, b.init("code", b.string(code))])))
}

pub(crate) struct Prepared<'c, 'o> {
    names: names::Names<'c>,
    each_index: FxHashMap<CompilerNodeIdentifier, String>,
    binding_groups: binding_groups::BindingGroups,
    waits: suspension::Waits<'c>,
    /// The module script, imports included. Upstream places it apart from `hoisted`, and the
    /// client and server place it differently.
    module: Vec<Statement<'o>>,
    hoisted: Vec<Statement<'o>>,
    instance: Vec<Statement<'o>>,
    /// Upstream `analysis.props_id`, which each target declares first in the component.
    props_id: Option<&'o BindingIdentifier<'o>>,
    /// The names the instance script exports, in source order.
    exports: Vec<script::Export<'o>>,
    custom_element: Option<&'c custom_element::CustomElement>,
    /// Upstream `analysis.name`: the component name, renamed if the source declares it.
    component_name: String,
}

/// Upstream's condition for the `$$props` parameter that both targets share; the client adds
/// its own for `$host` and bubbled events.
fn takes_props(an: &Analysis, res: &Resolution, exports: bool, tree: &CompilerSyntaxTree) -> bool {
    an.needs_context
        || res.uses_props()
        || exports
        || slot_element::has_slot_element(tree)
        || uses_slots(res)
}

/// Upstream `b.const(analysis.props_id, init)`, which declares the source's own identifier node
/// and so keeps its position.
fn props_id_declaration<'o>(
    b: &Builder<'o>,
    id: &BindingIdentifier<'_>,
    init: Expression<'o>,
) -> Statement<'o> {
    let declarator = b.declarator(b.binding_at(&id.name, id.span), Some(init));
    b.declaration(VariableDeclarationKind::Const, [declarator])
}

/// Upstream `analysis.uses_slots`: the component reads `$$slots`, which it declares from
/// `$.sanitize_slots`.
fn uses_slots(res: &Resolution) -> bool {
    res.unbound(|name| name == "$$slots")
        .any(|(_, references)| !references.is_empty())
}

/// The code of what this port refuses, which upstream compiles.
pub(crate) const UNSUPPORTED: &str = "unsupported";

/// The diagnostic for input this compiler does not lower yet. `what` is a singular subject.
fn unsupported<T>(what: &str, span: Span) -> Result<T, Diagnostic> {
    Err(Diagnostic::error(
        UNSUPPORTED,
        format!("{what} is not supported yet"),
        span,
    ))
}

/// An upstream error, whose message ends with the link to its documentation.
pub(crate) fn invalid<T>(
    code: &'static str,
    message: impl AsRef<str>,
    span: Span,
) -> Result<T, Diagnostic> {
    Err(error(code, message, span))
}
