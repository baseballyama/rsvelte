use oxc_ast::AstKind;
use oxc_ast::ast::ClassElement;
use oxc_semantic::SymbolId;
use rsvelte_svelte_semantic::compiler_syntax_tree::{ElementKind, MetadataTag};
use rsvelte_svelte_semantic::warnings::{
    Phase, Raised, Section, dollar_name_errors, rest_prop_member_errors,
};
use rsvelte_typescript_compile::features::{
    Feature, TemplateBody, first_svelte_runtime_feature_where, first_svelte_template_feature_where,
};
use rsvelte_typescript_tree::{document_span, node_span};
use rustc_hash::FxHashSet;

mod awaits;
mod const_cycles;
mod declarations;
mod default_exports;
pub(super) mod markup;
mod runes;
mod snippet_errors;
mod special_elements;

pub(super) use awaits::check as check_awaits;
pub(in crate::lower) use markup::each_key;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::resolve::Resolution;
use runes::script_and_template_errors;
pub(super) use runes::{Awaits, check_runes, check_runes_with, rejects_binding, script_error};

use super::blockers::{InstanceBody, instance_body};
use super::snippets::hoistable;
use super::{custom_element, stores, unsupported_syntax};
use crate::input::{CompileInput, Target};
use crate::rejection::{Reached, Rejection};

/// An error upstream raises as it parses, before any other.
pub(crate) const fn raised_in_parse() -> Raised {
    Raised {
        phase: Phase::Parse,
        section: Section::Template,
        at: 0,
    }
}

/// An error upstream's walk over the template raises at `at`.
const fn raised_in_walk(at: u32) -> Raised {
    raised_in_walk_of(Section::Template, at)
}

/// An error upstream's walk over `section` raises at `at`.
const fn raised_in_walk_of(section: Section, at: u32) -> Raised {
    Raised {
        phase: Phase::Walk,
        section,
        at,
    }
}

/// An error upstream raises as it builds `section`'s scopes, at `at`.
const fn raised_in_scopes_of(section: Section, at: u32) -> Raised {
    Raised {
        phase: Phase::Scopes,
        section,
        at,
    }
}

#[derive(Debug)]
pub(crate) struct Validation {
    pub(in crate::lower) custom_element: Option<custom_element::CustomElement>,
    pub(in crate::lower) stylesheet_injected: bool,
    /// The top-level snippets declared beside the component.
    pub(in crate::lower) hoistable: FxHashSet<SymbolId>,
    /// The store subscriptions (`$name`), in the order upstream declares them.
    pub(in crate::lower) stores: Vec<String>,
    /// How the instance script runs, when it may await.
    pub(in crate::lower) instance_body: Option<Box<InstanceBody>>,
}

impl Validation {
    /// With the `css: 'injected'` option, which `<svelte:options>` can only ask for too.
    pub(crate) const fn configured(mut self, inject_stylesheet: bool) -> Self {
        self.stylesheet_injected |= inject_stylesheet;
        self
    }

    /// Upstream `inject_styles`: no stylesheet file, and the minified stylesheet in the module.
    pub(crate) const fn injects_stylesheet(&self) -> bool {
        self.stylesheet_injected || self.custom_element.is_some()
    }

    /// Whether `target`'s module adds the stylesheet; the server never adds a custom element's.
    pub(crate) const fn embeds_stylesheet(&self, target: Target) -> bool {
        match target {
            Target::Client => self.injects_stylesheet(),
            Target::Server => self.stylesheet_injected && self.custom_element.is_none(),
        }
    }
}

pub(crate) fn validate(
    input: &CompileInput<'_>,
    res: &Resolution,
    custom_element: bool,
) -> Result<Validation, Rejection> {
    validate_unit(input, res, Unit::Component, Erasure::Svelte, custom_element)
}

/// [`validate`] for a component whose TypeScript `erasure` erases.
pub(crate) fn validate_erased(
    input: &CompileInput<'_>,
    res: &Resolution,
    erasure: Erasure,
) -> Result<Validation, Rejection> {
    validate_unit(input, res, Unit::Component, erasure, false)
}

/// What erases a component's TypeScript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erasure {
    /// Svelte, which refuses each feature with a runtime value.
    Svelte,
    /// A preprocessor, which transpiles all but the features `ESNext` may get of each script it
    /// takes; Svelte erases the other.
    Preprocessor { module: bool, instance: bool },
}

impl Erasure {
    /// The features Svelte refuses in the component's module script, or in its instance script,
    /// once this has erased the rest.
    const fn refused(self, of_module: bool) -> fn(Feature) -> bool {
        let transpiled = match self {
            Self::Svelte => false,
            Self::Preprocessor { module, instance } => {
                if of_module {
                    module
                } else {
                    instance
                }
            }
        };
        if transpiled {
            |feature| matches!(feature, Feature::Decorator | Feature::Accessor)
        } else {
            |feature| !port_refuses(feature)
        }
    }
}

/// What upstream compiles, which decides the checks only a component gets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    /// Upstream erases its types itself, rejecting a TypeScript feature with a runtime meaning.
    Component,
    /// A `.svelte.js` or `.svelte.ts` module, whose types TypeScript's emit erases first.
    Module,
}

impl Unit {
    /// Whether upstream's analysis reads `import A = B.C` as declaring `A`: TypeScript's emit
    /// writes it as a variable, and upstream's own stripping keeps it for its scopes to skip.
    pub(crate) fn binds_import_alias(self) -> bool {
        self == Self::Module
    }

    /// Whether the erasure before upstream's analysis removes `element` from its class:
    /// `remove_typescript_nodes` removes an index signature, a `declare` or abstract field and a
    /// method without a body. A module's is done.
    pub(crate) fn erases_member(self, element: &ClassElement<'_>) -> bool {
        self == Self::Component
            && match element {
                ClassElement::TSIndexSignature(_) => true,
                ClassElement::PropertyDefinition(p) => p.declare || p.r#type.is_abstract(),
                ClassElement::MethodDefinition(m) => m.value.body.is_none(),
                _ => false,
            }
    }
}

/// Acorn's check of a module's `export { … }` lists, as it finishes parsing. In a component's
/// script upstream turns it off and raises `export_undefined` after its analysis.
fn check_module_exports(input: &CompileInput<'_>, res: &Resolution) -> Result<(), Diagnostic> {
    let component = input.component;
    let program = component
        .javascript
        .get_program(component.module.expect("a module is one program"));
    match snippet_errors::undefined_exports(program, res.scoping(), |_| true).next() {
        Some((_, local)) => crate::lower::invalid(
            "js_parse_error",
            format!("Export '{}' is not defined", local.name),
            node_span(local),
        ),
        None => Ok(()),
    }
}

pub(crate) fn validate_unit(
    input: &CompileInput<'_>,
    res: &Resolution,
    unit: Unit,
    erasure: Erasure,
    custom_element_option: bool,
) -> Result<Validation, Rejection> {
    // Acorn rejects at parse time what oxc's semantic checker finds after the parser.
    if let Some(error) = rsvelte_svelte_semantic::javascript_error::parse_error(res) {
        return Err(Rejection::parsing(error));
    }
    if res.awaits() {
        check_awaits(input).map_err(Rejection::parsing)?;
    }
    if unit == Unit::Module {
        check_module_exports(input, res).map_err(Rejection::parsing)?;
    }
    let special_elements::SvelteOptions {
        custom_element,
        stylesheet_injected,
    } = special_elements::parse_time_checks(input).map_err(Rejection::parsing)?;
    let custom_element = custom_element
        .or_else(|| custom_element_option.then_some(custom_element::CustomElement::UNNAMED));
    let typescript = unit == Unit::Component && has_typescript_feature(input, res);
    // Upstream erases the types right after it parses, before it analyzes.
    if typescript {
        check_typescript(input, res, erasure).map_err(Rejection::parsing)?;
    }
    let names = stores::StoreSubscriptions::new(input, res);
    let mut errors = snippet_errors::errors(input, res);
    if unit == Unit::Component {
        errors.extend(default_exports::errors(input));
    }
    check_analysis(input, res, &names, unit, errors, custom_element.is_some())?;
    let stores = names.subscriptions(res);
    let instance_body = match input.component.instance {
        Some(program) if input.experimental_async && res.awaits() => {
            let program = input.component.javascript.get_program(program);
            Some(Box::new(instance_body(program, res, &stores)))
        }
        _ => None,
    };
    let hoistable = hoistable(input, res, &names, instance_body.as_deref());
    snippet_errors::check_exports(input, res, &hoistable, unit)?;
    const_cycles::check(input, res)?;
    // A refusal waits for the scripts' errors, which the rune checks raise only later.
    let refused = (if typescript {
        refuse_typescript(input, res)
    } else {
        Ok(())
    })
    .and_then(|()| unsupported_syntax::refuse(input, res));
    if let Err(refusal) = refused {
        let script = script_error(input, res, unit, custom_element.is_some());
        return Err(script.map_or(refusal, |(_, error)| error).into());
    }
    Ok(Validation {
        custom_element,
        stylesheet_injected,
        hoistable,
        stores,
        instance_body,
    })
}

/// The first error of the rune checks, which upstream raises in runes mode as it walks the scripts
/// and the template's expressions, after what [`validate`] checks; without the `experimental_async`
/// of the scripts and the template, which the analysis's warnings raise where `experimental.async`
/// decides it.
pub(crate) fn rune_error(
    input: &CompileInput<'_>,
    res: &Resolution,
    validated: &Validation,
) -> Option<(Raised, Diagnostic)> {
    let custom_element = validated.custom_element.is_some();
    let error = check_runes_with(
        input,
        res,
        Unit::Component,
        (Target::Client, false),
        custom_element,
        Awaits::Analysis,
    )
    .err()?;
    let at = error.span.start_offset;
    Some((raised_in_walk_of(input.component.section(at), at), error))
}

/// The errors of [`validate`] that upstream raises in legacy mode too, with when it raises each:
/// the scripts' syntax and `<svelte:options>` as it parses, then the first of the template walk.
/// Apart, a TypeScript feature with a runtime meaning, which it refuses after the analysis.
pub(crate) fn mode_independent_errors(
    input: &CompileInput<'_>,
    res: &Resolution,
    erasure: Erasure,
) -> CompileErrors {
    let parse = |error| (raised_in_parse(), error);
    let mut raised = Vec::new();
    if let Some(error) = rsvelte_svelte_semantic::javascript_error::parse_error(res) {
        raised.push(parse(error));
    } else {
        raised.extend(check_awaits(input).err().map(parse));
    }
    raised.extend(special_elements::parse_time_checks(input).err().map(parse));
    raised.extend(template_error(input, res).map(|(at, error)| (raised_in_walk(at), error)));
    CompileErrors {
        raised,
        after_analysis: (check_typescript(input, res, erasure))
            .and_then(|()| refuse_typescript(input, res))
            .err(),
    }
}

/// What [`crate::compile_errors`] finds.
#[derive(Debug, Default)]
pub struct CompileErrors {
    /// The errors upstream raises before or during its analysis, in no order.
    pub raised: Vec<(Raised, Diagnostic)>,
    /// The error it raises once the analysis passes.
    pub after_analysis: Option<Diagnostic>,
}

/// Upstream's analysis errors in its order: the first it raises as it builds the scopes, then
/// `$$props` and `$$restProps`, then the first its walk meets. `template` holds those of the
/// template that the walk over elements does not find.
///
/// # Errors
///
/// The first such error, with how far upstream has got when it raises it.
pub(super) fn check_analysis(
    input: &CompileInput<'_>,
    res: &Resolution,
    names: &stores::StoreSubscriptions<'_>,
    unit: Unit,
    mut errors: Vec<(Raised, Diagnostic)>,
    custom_element: bool,
) -> Result<(), Rejection> {
    let component = input.component;
    errors.extend(declarations::duplicates(input, res));
    errors.extend(dollar_name_errors(
        component.javascript,
        component.instance,
        component.module,
        res,
        true,
    ));
    errors.extend(rest_prop_member_errors(
        component.javascript,
        component.instance,
        component.module,
        res,
        true,
    ));
    errors.extend(template_error(input, res).map(|(at, error)| (raised_in_walk(at), error)));
    // Upstream raises these once its walk is done, in this order.
    let after_walk = [
        markup::mixed_syntaxes(input),
        markup::slot_snippet_conflict(input, res, custom_element),
    ];
    errors.extend(
        after_walk
            .into_iter()
            .flatten()
            .map(|error| (raised_in_walk(u32::MAX), error)),
    );
    // The rune walk's template error, which upstream meets in the same walk as the template's.
    let script = (errors.iter())
        .any(|(raised, _)| raised.section == Section::Template)
        .then(|| {
            let (script, template) = script_and_template_errors(input, res, unit, custom_element);
            if let Some(error) = template.filter(|error| error.code != crate::lower::UNSUPPORTED) {
                errors.push((raised_in_walk(error.span.start_offset), error));
            }
            script
        });
    // A walk error waits for the scripts' first, which the later rune checks raise anyway.
    if errors.iter().any(|(raised, _)| raised.phase == Phase::Walk)
        && let Some((section, error)) =
            script.unwrap_or_else(|| script_error(input, res, unit, custom_element))
    {
        errors.push((raised_in_walk_of(section, error.span.start_offset), error));
    }
    errors.sort_by_key(|&(raised, _)| raised);
    let mut errors = errors.into_iter().peekable();
    if let Some((_, error)) = errors.next_if(|(raised, _)| raised.phase == Phase::Scopes) {
        return Err(Rejection::parsing(error));
    }
    (names.check(input, res, unit)).map_err(|error| Rejection::at(Reached::Names, error))?;
    injected_stylesheet(input).map_err(|error| Rejection::at(Reached::Options, error))?;
    check_legacy_props(input, res)?;
    errors.next().map_or(Ok(()), |(_, error)| Err(error.into()))
}

/// The first error upstream's walk over the template raises, which it raises in either mode,
/// with where the walk raises it.
pub(super) fn template_error(
    input: &CompileInput<'_>,
    res: &Resolution,
) -> Option<(u32, Diagnostic)> {
    [
        special_elements::special_element_error(input),
        markup::check(input, res),
    ]
    .into_iter()
    .filter_map(Result::err)
    .min_by_key(|&(at, _)| at)
}

/// Upstream refuses `<svelte:options css="injected">` beside a custom renderer, whose nodes no
/// document holds.
fn injected_stylesheet(input: &CompileInput<'_>) -> Result<(), Diagnostic> {
    if !input.renderer.is_named() {
        return Ok(());
    }
    let tree = input.component.compiler_syntax_tree;
    let stylesheet = (tree.elements())
        .filter(|(_, el)| el.kind == ElementKind::Metadata(Some(MetadataTag::Options)))
        .flat_map(|(_, el)| tree.attributes(el.attributes))
        .find(|a| a.name.text(input.component.source_text) == "css");
    stylesheet.map_or(Ok(()), |a| {
        incompatible_with_custom_renderer("`css: 'injected'`", a.span)
    })
}

fn incompatible_with_custom_renderer<T>(what: &str, span: Span) -> Result<T, Diagnostic> {
    crate::lower::invalid(
        "incompatible_with_custom_renderer",
        format!("{what} is not compatible with `customRenderer`"),
        span,
    )
}

/// Upstream `legacy_props_invalid` and `legacy_rest_props_invalid` at a name no script declares.
fn check_legacy_props(input: &CompileInput<'_>, res: &Resolution) -> Result<(), Diagnostic> {
    // Upstream reads `$$props` first, and meets the scripts' references before the template's.
    let scripted = |offset| input.component.section(offset) != Section::Template;
    for (name, code, message) in [
        (
            "$$props",
            "legacy_props_invalid",
            "Cannot use `$$props` in runes mode",
        ),
        (
            "$$restProps",
            "legacy_rest_props_invalid",
            "Cannot use `$$restProps` in runes mode",
        ),
    ] {
        let first = res
            .unbound(|n| n == name)
            .flat_map(|(_, references)| references.into_iter().map(|r| res.reference_span(r)))
            .min_by_key(|span| (!scripted(span.start), span.start));
        if let Some(span) = first {
            return crate::lower::invalid(code, message, document_span(span));
        }
    }
    Ok(())
}

/// Upstream `state_invalid_placement`, which the rune walk and the markup walk both raise.
fn state_invalid_placement<T>(rune: &str, span: Span) -> Result<T, Diagnostic> {
    crate::lower::invalid(
        "state_invalid_placement",
        format!(
            "`{rune}(...)` can only be used as a variable declaration initializer, a class field \
             declaration, or the first assignment to a class field at the top level of the \
             constructor."
        ),
        span,
    )
}

/// Whether the scripts hold any feature [`check_typescript`] or [`refuse_typescript`] looks for,
/// so that a component without one is walked once instead of once for each.
pub(super) fn has_typescript_feature(input: &CompileInput<'_>, res: &Resolution) -> bool {
    first_typescript_feature(input, res, |_| |_| true).is_err()
}

/// Upstream's refusal of a TypeScript feature with a runtime value that `erasure` leaves, which it
/// raises as it erases the types, before it analyzes.
pub(super) fn check_typescript(
    input: &CompileInput<'_>,
    res: &Resolution,
    erasure: Erasure,
) -> Result<(), Diagnostic> {
    first_typescript_feature(input, res, |of_module| erasure.refused(of_module))
}

/// This port's refusal of a TypeScript feature upstream keeps and prints, which waits for every
/// error upstream raises.
pub(super) fn refuse_typescript(
    input: &CompileInput<'_>,
    res: &Resolution,
) -> Result<(), Diagnostic> {
    first_typescript_feature(input, res, |_| port_refuses)
}

/// What upstream keeps as it is and this compiler does not lower.
const fn port_refuses(feature: Feature) -> bool {
    matches!(feature, Feature::ImportEquals | Feature::ExportAssignment)
}

fn first_typescript_feature(
    input: &CompileInput<'_>,
    res: &Resolution,
    wanted: impl Fn(bool) -> fn(Feature) -> bool,
) -> Result<(), Diagnostic> {
    let javascript = input.component.javascript;
    let mut programs = [
        (true, input.component.module),
        (false, input.component.instance),
    ]
    .map(|(of_module, p)| p.map(|p| (of_module, javascript.get_program(p))));
    // The parser met the scripts in document order.
    programs.sort_by_key(|p| p.map(|(_, p)| p.span.start));
    // The template is TypeScript only in a component whose scripts are.
    let typescript = (programs.iter().flatten()).any(|(_, p)| p.source_type.is_typescript());
    let scripts = programs.map(|p| p.map(|(_, p)| p.span));
    // Upstream walks the template before the scripts.
    let in_template = typescript
        .then(|| first_template_feature(&scripts, res, wanted(false)))
        .flatten();
    let in_scripts = || {
        (programs.into_iter().flatten()).find_map(|(of_module, program)| {
            first_svelte_runtime_feature_where(program, wanted(of_module))
        })
    };
    match in_template.or_else(in_scripts) {
        Some((feature, span)) => Err(typescript_invalid_feature(feature, document_span(span))),
        None => Ok(()),
    }
}

/// The first feature `wanted` keeps in the template's code, which upstream walks before the
/// scripts: only its outermost functions and classes can hold one.
fn first_template_feature(
    scripts: &[Option<oxc_span::Span>],
    res: &Resolution,
    wanted: fn(Feature) -> bool,
) -> Option<(Feature, oxc_span::Span)> {
    let (scoping, nodes) = (res.scoping(), res.semantic().nodes());
    let body = |scope| match nodes.kind(scoping.get_node_id(scope)) {
        AstKind::Function(it) => Some((it.span, TemplateBody::Function(it))),
        AstKind::ArrowFunctionExpression(it) => Some((it.span, TemplateBody::Arrow(it))),
        AstKind::Class(it) => Some((it.span, TemplateBody::Class(it))),
        _ => None,
    };
    let in_scripts =
        |span: oxc_span::Span| scripts.iter().flatten().any(|s| s.contains_inclusive(span));
    // A function or a class inside another is walked with it.
    let outermost = |scope| !(scoping.scope_ancestors(scope).skip(1)).any(|s| body(s).is_some());
    (scoping.scope_descendants_from_root())
        .filter_map(|scope| body(scope).map(|(span, it)| (scope, span, it)))
        .filter(|&(scope, span, _)| !in_scripts(span) && outermost(scope))
        .filter_map(|(_, _, it)| first_svelte_template_feature_where(it, wanted))
        .min_by_key(|(_, span)| span.start)
}

/// Upstream's code for a TypeScript feature with a runtime value.
pub(crate) const TYPESCRIPT_FEATURE: &str = "typescript_invalid_feature";

/// Upstream `remove_typescript_nodes` erases types and refuses what has a runtime value; what it
/// keeps for esrap to print, this compiler does not lower.
fn typescript_invalid_feature(feature: Feature, span: Span) -> Diagnostic {
    let feature = match feature {
        Feature::Enum => "enums",
        Feature::NamespaceWithValues => "namespaces with non-type nodes",
        Feature::Decorator => "decorators (related TSC proposal is not stage 4 yet)",
        Feature::Accessor => "accessor fields (related TSC proposal is not stage 4 yet)",
        Feature::ParameterProperty => "accessibility modifiers on constructor parameters",
        Feature::ImportEquals => {
            return Diagnostic::error(
                crate::lower::UNSUPPORTED,
                "`import name = …` is not supported yet",
                span,
            );
        }
        Feature::ExportAssignment => {
            return Diagnostic::error(
                crate::lower::UNSUPPORTED,
                "`export = …` is not supported yet",
                span,
            );
        }
    };
    crate::lower::error(
        TYPESCRIPT_FEATURE,
        format!(
            "TypeScript language features like {feature} are not natively supported, and their \
             use is generally discouraged. Outside of `<script>` tags, these features are not \
             supported. For use within `<script>` tags, you will need to use a preprocessor to \
             convert it to JavaScript before it gets passed to the Svelte compiler. If you are \
             using `vitePreprocess`, make sure to specifically enable preprocessing script tags \
             (`vitePreprocess({{ script: true }})`)"
        ),
        span,
    )
}
