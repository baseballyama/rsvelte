//! Compile artifacts cached within a document.

use rsvelte_kernel::computation::database::{Artifact, DocumentContext, Facet};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::renderer::Rendered;
use rsvelte_svelte_semantic::{Analyzed, Resolved, component_input};

use crate::lower::{CompileErrors, Erasure, TYPESCRIPT_FEATURE, UNSUPPORTED};

#[derive(Debug)]
pub struct Planned;

impl Artifact for Planned {
    type Output = Option<crate::render_plan::RenderPlan>;

    const NAME: &'static str = "svelte.render_plan";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        render_plan(context, false)
    }
}

/// The render plan of a development build, which runs the template's `{$inspect(…)}` tags.
#[derive(Debug)]
pub(crate) struct DevelopmentPlanned;

impl Artifact for DevelopmentPlanned {
    type Output = Option<crate::render_plan::RenderPlan>;

    const NAME: &'static str = "svelte.render_plan.development";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        render_plan(context, true)
    }
}

fn render_plan(context: &DocumentContext<'_>, dev: bool) -> Option<crate::render_plan::RenderPlan> {
    Some(crate::render_plan::RenderPlan::build(
        &compile_input(context)?,
        context.get::<Resolved>().as_ref()?,
        dev,
    ))
}

/// The document's component with the host's compile options.
pub(crate) fn compile_input<'a>(
    context: &'a DocumentContext<'_>,
) -> Option<crate::CompileInput<'a>> {
    let configuration = context.facet::<CompileConfiguration>();
    Some(crate::CompileInput {
        component: component_input(context)?,
        preserve_whitespace: configuration.is_some_and(|c| c.preserve_whitespace),
        renderer: context.get::<Rendered>(),
        experimental_async: configuration.is_some_and(|c| c.experimental_async),
    })
}

#[derive(Debug)]
pub struct ScopedStylesheet;

impl Artifact for ScopedStylesheet {
    type Output = Option<String>;

    const NAME: &'static str = "svelte.css";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let an = context.get::<Analyzed>().as_ref()?;
        let mode = if context
            .get::<Validated>()
            .as_ref()
            .ok()?
            .injects_stylesheet()
        {
            rsvelte_stylesheet_compile::scope::RenderMode::Minify
        } else {
            rsvelte_stylesheet_compile::scope::RenderMode::Preserve
        };
        crate::stylesheet::scoped_stylesheet_with_mode(
            &component_input(context)?,
            an,
            context.get::<Identified>().as_ref().ok()?,
            mode,
        )
    }
}

/// The scoped stylesheet of a development build, which is never minified and keeps empty rules.
#[derive(Debug)]
pub(crate) struct DevelopmentStylesheet;

impl Artifact for DevelopmentStylesheet {
    type Output = Option<String>;

    const NAME: &'static str = "svelte.css.development";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        crate::stylesheet::scoped_stylesheet_with_mode(
            &component_input(context)?,
            context.get::<Analyzed>().as_ref()?,
            context.get::<Identified>().as_ref().ok()?,
            rsvelte_stylesheet_compile::scope::RenderMode::Development,
        )
    }
}

/// The development stylesheet a module injects, which ends with its source map as a
/// `sourceMappingURL` comment.
#[derive(Debug)]
pub(crate) struct MappedStylesheet;

impl Artifact for MappedStylesheet {
    type Output = Option<String>;

    const NAME: &'static str = "svelte.css.development.mapped";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let (code, map) = mapped_stylesheet(context, true)?;
        if code.is_empty() {
            return Some(code);
        }
        let url = rsvelte_stylesheet_compile::scope::source_mapping_url(&map);
        Some(format!("{code}\n/*# sourceMappingURL={url} */"))
    }
}

/// The scoped stylesheet unminified, and its source map as JSON: a development one keeps the rules
/// it would empty.
pub(crate) fn mapped_stylesheet(
    context: &DocumentContext<'_>,
    dev: bool,
) -> Option<(String, String)> {
    let input = component_input(context)?;
    let analysis = context.get::<Analyzed>().as_ref()?;
    let identity = context.get::<Identified>().as_ref().ok()?;
    let sheet = input.style?;
    let hash = identity.stylesheet_hash.as_deref()?;
    let mode = if dev {
        rsvelte_stylesheet_compile::scope::RenderMode::Development
    } else {
        rsvelte_stylesheet_compile::scope::RenderMode::Preserve
    };
    Some(rsvelte_stylesheet_compile::scope::render_mapped(
        input.source_text,
        sheet,
        &analysis.stylesheet_used,
        &analysis.stylesheet_scoped,
        hash,
        mode,
        // The official map names the file as the caller wrote it.
        input.given,
    ))
}

#[derive(Debug)]
pub struct Identified;

impl Artifact for Identified {
    type Output = Result<crate::OutputIdentity, Diagnostic>;

    const NAME: &'static str = "svelte.output_identity";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let input = component_input(context).ok_or_else(|| {
            rsvelte_svelte_syntax::fully_parsed(context)
                .expect_err("missing input follows a parse error")
                .clone()
        })?;
        let default = crate::Configuration::default();
        let configuration = context
            .facet::<CompileConfiguration>()
            .map_or(&default, |value| value.as_ref());
        crate::OutputIdentity::build_with_configuration(&input, configuration).map_err(|error| {
            Diagnostic::error(
                "svelte.compile.css-hash",
                error.to_string(),
                rsvelte_kernel::source::positions::Span::new(0, 0),
            )
        })
    }
}

#[derive(Debug)]
pub(crate) struct CompileConfiguration;

impl Facet for CompileConfiguration {
    type Output = std::sync::Arc<crate::Configuration>;

    const NAME: &'static str = "svelte.compile.configuration";
}

/// The `customElement` option.
pub(crate) fn custom_element_option(context: &DocumentContext<'_>) -> bool {
    context
        .facet::<CompileConfiguration>()
        .is_some_and(|configuration| configuration.custom_element)
}

#[derive(Debug)]
pub(crate) struct Validated;

impl Artifact for Validated {
    type Output = Result<crate::lower::Validation, crate::rejection::Rejection>;

    const NAME: &'static str = "svelte.validate";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let input = compile_input(context).expect("a parsed component is lowered to HIR");
        let res = context
            .get::<Resolved>()
            .as_ref()
            .expect("a parsed component is resolved");
        let configuration = context.facet::<CompileConfiguration>();
        let inject_stylesheet = match configuration.map(|configuration| &configuration.stylesheet) {
            None | Some(crate::StylesheetPlacement::External) => false,
            Some(crate::StylesheetPlacement::Injected) => true,
            Some(crate::StylesheetPlacement::Decided(function)) => function
                .call(input.component.filename)
                .map_err(|error| error.0)
                .and_then(|decided| crate::injects_stylesheet(Some(&decided)))
                .map_err(|error| {
                    Diagnostic::error(
                        "svelte.compile.css",
                        error,
                        rsvelte_kernel::source::positions::Span::new(0, 0),
                    )
                })?,
        };
        crate::lower::validate(&input, res, custom_element_option(context))
            // Upstream returns the style sheet of a custom renderer's component, which no document
            // holds.
            .map(|validation| {
                validation.configured(inject_stylesheet && !input.renderer.is_named())
            })
    }
}

/// The errors `compile` raises for the component once `erasure` erased its TypeScript.
///
/// These are the ones this port knows, without what it does not lower yet; without `runes`, those
/// upstream raises only in runes mode are left out.
#[must_use]
pub fn compile_errors(
    context: &DocumentContext<'_>,
    runes: bool,
    erasure: Erasure,
) -> CompileErrors {
    // A style sheet that does not parse leaves no input, though lint may strip that style.
    let (Some(input), Some(res)) = (compile_input(context), context.get::<Resolved>().as_ref())
    else {
        return CompileErrors::default();
    };
    // Validation assumes runes mode, as every compile here runs in it.
    let lint_raises = |error: &Diagnostic| {
        error.code != UNSUPPORTED
            && !GENERATED.contains(&&*error.code)
            && (runes || !RUNES_ONLY.contains(&&*error.code))
    };
    let transpiled;
    let validated = match context.get::<Validated>() {
        Err(error) if erasure != Erasure::Svelte && error.diagnostic.code == TYPESCRIPT_FEATURE => {
            transpiled = crate::lower::validate_erased(&input, res, erasure);
            &transpiled
        }
        validated => validated,
    };
    let validated = validated
        .as_ref()
        .map_err(|rejection| &rejection.diagnostic);
    match validated {
        Ok(options) => {
            let raised = crate::lower::rune_error(&input, res, options)
                .filter(|(_, error)| lint_raises(error))
                .into_iter()
                .collect();
            return CompileErrors {
                raised,
                after_analysis: None,
            };
        }
        Err(error) if lint_raises(error) => {
            return CompileErrors {
                raised: vec![(crate::lower::raised_in_parse(), error.clone())],
                after_analysis: None,
            };
        }
        // The checks after it still run.
        Err(_) => {}
    }
    let mut errors = crate::lower::mode_independent_errors(&input, res, erasure);
    errors.raised.retain(|(_, error)| error.code != UNSUPPORTED);
    errors.after_analysis = errors
        .after_analysis
        .filter(|error| error.code != UNSUPPORTED);
    errors
}

/// The errors of [`Validated`] that upstream raises as it generates code, which
/// `generate: false` skips.
const GENERATED: &[&str] = &["const_tag_invalid_reference", "const_tag_cycle"];

/// What validation raises that upstream's analysis raises only in runes mode; the analysis's
/// own `$` name checks cover legacy mode.
const RUNES_ONLY: &[&str] = &[
    "attribute_invalid_sequence_expression",
    "attribute_unquoted_sequence",
    "block_unexpected_character",
    "dollar_binding_invalid",
    "dollar_prefix_invalid",
    "duplicate_class_field",
    "each_item_invalid_assignment",
    "import_svelte_internal_forbidden",
    "legacy_export_invalid",
    "legacy_props_invalid",
    "legacy_reactive_statement_invalid",
    "legacy_rest_props_invalid",
    "state_field_duplicate",
    "state_field_invalid_assignment",
];

/// Registers what [`compile_errors`] reads.
pub fn register_validation(registry: &mut Registry) {
    rsvelte_svelte_semantic::register(registry);
    registry.artifact::<Validated>();
}
