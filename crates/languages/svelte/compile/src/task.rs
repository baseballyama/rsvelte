use std::sync::Arc;

use oxc_allocator::Allocator;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::emitter::Emitter;
use rsvelte_kernel::performance::measurement;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::LineBreaks;
use rsvelte_svelte_semantic::renderer::RendererOption;
use rsvelte_svelte_semantic::warnings::Ignores;
use rsvelte_svelte_semantic::{Analyzed, Lowered, Resolved};
use rsvelte_svelte_syntax::Parsed;
use rsvelte_typescript_compile::print;

use crate::computation::{DevelopmentPlanned, DevelopmentStylesheet, MappedStylesheet, Validated};
use crate::rejection::Rejection;
use crate::{Development, Identified, Planned, ScopedStylesheet, Target, lower};

pub static PLUGIN: Plugin = Plugin {
    identifier: "svelte.compile",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[Dependency {
        identifier: "svelte.semantic",
        requirement: concat!("=", env!("CARGO_PKG_VERSION")),
    }],
};

pub fn register(registry: &mut Registry) {
    registry.plugin(&PLUGIN);
    rsvelte_svelte_semantic::register(registry);
    registry
        .artifact::<Identified>()
        .artifact::<Planned>()
        .artifact::<DevelopmentPlanned>()
        .artifact::<ScopedStylesheet>()
        .artifact::<DevelopmentStylesheet>()
        .artifact::<MappedStylesheet>()
        .artifact::<Validated>()
        .artifact::<crate::warnings::Warned>()
        .artifact::<crate::module::ReadModule>()
        .task(Compile::new(Target::Client, Development::default()))
        .task(Compile::new(Target::Server, Development::default()))
        .task(Compile::new(Target::Client, Development::DEV))
        .task(Compile::new(Target::Server, Development::DEV))
        .task(Compile::new(Target::Client, Development::HMR))
        .task(Compile {
            mapped: true,
            ..Compile::new(Target::Client, Development::default())
        })
        .task(Compile {
            mapped: true,
            ..Compile::new(Target::Server, Development::default())
        })
        .task(crate::CompileModule {
            target: Target::Client,
            dev: false,
        })
        .task(crate::CompileModule {
            target: Target::Server,
            dev: false,
        })
        .task(crate::CompileModule {
            target: Target::Client,
            dev: true,
        })
        .task(crate::CompileModule {
            target: Target::Server,
            dev: true,
        })
        .task(crate::Warn)
        .task(Parse { loose: false })
        .task(Parse { loose: true });
}

pub fn register_with_configuration(registry: &mut Registry, configuration: crate::Configuration) {
    register(registry);
    configure(registry, Arc::new(configuration), |document| {
        rsvelte_svelte_syntax::matches(document) || crate::module::matches(document)
    });
}

/// Compiles the documents for which `applies` holds with `configuration`, whose renderer every
/// tool of the registry checks them for: they share one lowering of a component.
pub(crate) fn configure(
    registry: &mut Registry,
    configuration: Arc<crate::Configuration>,
    applies: fn(&Document) -> bool,
) {
    let renderer = configuration.renderer.clone();
    registry.provide::<RendererOption>("svelte", applies, move |_| renderer.clone());
    registry.provide::<crate::computation::CompileConfiguration>("svelte", applies, move |_| {
        Arc::clone(&configuration)
    });
}

/// The modern AST, as `parse` writes it, strict or loose.
#[derive(Debug)]
pub(crate) struct Parse {
    pub(crate) loose: bool,
}

impl Task for Parse {
    fn identifier(&self) -> &'static str {
        if self.loose {
            "svelte.parse/loose"
        } else {
            "svelte.parse/modern"
        }
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        let parsed = if self.loose {
            crate::parse::parse(context.source_text(), true)
        } else {
            rsvelte_svelte_semantic::javascript_error::fully_parsed(context)
                .map(|component| crate::parse::print(context.source_text(), component))
        };
        match parsed {
            Ok(syntax_tree) => out.file("ast.json", syntax_tree.json()),
            Err(diagnostic) => out.diagnostics.push(diagnostic),
        }
    }
}

#[derive(Debug)]
pub struct Compile {
    pub target: Target,
    /// Also writes the module's source map, `js.map`.
    pub mapped: bool,
    pub development: Development,
}

impl Compile {
    #[must_use]
    pub const fn new(target: Target, development: Development) -> Self {
        Self {
            target,
            mapped: false,
            development,
        }
    }
}

impl Task for Compile {
    fn identifier(&self) -> &'static str {
        let Development { dev, hmr } = self.development;
        match (self.target, self.mapped, dev, hmr) {
            (Target::Client, false, false, _) => "svelte.compile/client",
            (Target::Server, false, false, _) => "svelte.compile/server",
            (Target::Client, false, true, false) => "svelte.compile/client-dev",
            (Target::Server, false, true, _) => "svelte.compile/server-dev",
            (Target::Client, false, true, true) => "svelte.compile/client-hmr",
            (Target::Client, true, ..) => "svelte.compile.sourcemap/client",
            (Target::Server, true, ..) => "svelte.compile.sourcemap/server",
        }
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        match compiled(context, self.target, self.development, self.mapped) {
            Ok(compiled) => {
                if self.mapped {
                    let map = compiled.javascript.source_map(
                        context.source_text(),
                        context.lines(LineBreaks::Newline),
                        crate::compiler::source_name(&context.document.path),
                    );
                    out.file("js.map", map);
                }
                out.file("js", compiled.javascript.out);
                // An empty stylesheet is no file, as the official output writes none.
                if let Some(stylesheet) = compiled.stylesheet.filter(|s| !s.is_empty()) {
                    out.file("css", stylesheet.to_owned());
                }
                out.diagnostics.extend(compiled.warnings.iter().cloned());
            }
            Err(rejection) => out.diagnostics.push(rejection.diagnostic),
        }
    }
}

/// One target's output: the module, the stylesheet when the component does not inject it, and the
/// warnings `compile` shows.
pub(crate) struct Compiled<'a> {
    pub(crate) javascript: Emitter,
    pub(crate) stylesheet: Option<&'a str>,
    pub(crate) warnings: &'a [Diagnostic],
    /// How many of `warnings`, from the first, the compiler emits before its analysis.
    pub(crate) warnings_before_analysis: usize,
}

/// # Errors
///
/// What [`lower_document`] rejects, then the error that stops the warnings, with how far the
/// official compiler had got when it raised it.
pub(crate) fn compiled<'a>(
    context: &'a DocumentContext<'_>,
    target: Target,
    development: Development,
    mapped: bool,
) -> Result<Compiled<'a>, Rejection> {
    let javascript = rsvelte_typescript_tree::with_scratch_arena(|allocator| {
        let module = lowered(context, target, development, allocator)?;
        let _p = measurement::phase("js.print");
        Ok::<_, Rejection>(print::emit_with(
            &module.program,
            mapped.then(|| context.lines(LineBreaks::Newline)),
            module.layout(),
        ))
    })?;
    let validated = context.get::<Validated>().as_ref().map_err(Clone::clone)?;
    let stylesheet = if validated.injects_stylesheet() {
        None
    } else {
        stylesheet(context, development.dev)
    };
    let shown = (context.get::<crate::warnings::Warned>().as_ref()).map_err(Clone::clone)?;
    Ok(Compiled {
        javascript,
        stylesheet,
        warnings: shown.of(target),
        warnings_before_analysis: shown.before_analysis(target),
    })
}

/// One target's module, lowered from the document's artifacts exactly as the compile task lowers
/// it, so a caller that needs more than the printed text (such as its mappings) sees the same
/// module.
///
/// # Errors
///
/// The first [`Diagnostic`]: the parse error, the CSS hash function's failure, a rejected option,
/// or what the port does not handle yet.
///
/// # Panics
///
/// If a parsed component lacks its compiler tree, resolution, analysis or render plan, which every
/// registered Svelte document has.
pub fn lower_document<'o>(
    context: &'o DocumentContext<'_>,
    target: Target,
    development: Development,
    allocator: &'o Allocator,
) -> Result<lower::Output<'o>, Diagnostic> {
    lowered(context, target, development, allocator).map_err(|rejection| rejection.diagnostic)
}

/// [`lower_document`], with how far the official compiler had got when it raised its error.
fn lowered<'o>(
    context: &'o DocumentContext<'_>,
    target: Target,
    development: Development,
    allocator: &'o Allocator,
) -> Result<lower::Output<'o>, Rejection> {
    rsvelte_svelte_semantic::javascript_error::fully_parsed(context).map_err(Rejection::parsing)?;
    let identity = context.get::<Identified>().as_ref().map_err(Clone::clone)?;
    let validated = context.get::<Validated>().as_ref().map_err(Clone::clone)?;
    let input =
        crate::computation::compile_input(context).expect("a parsed component is lowered to HIR");
    let res = context
        .get::<Resolved>()
        .as_ref()
        .expect("a parsed component is resolved");
    let an = context
        .get::<Analyzed>()
        .as_ref()
        .expect("a parsed component is analysed");
    let plan = if development.dev {
        context.get::<DevelopmentPlanned>()
    } else {
        context.get::<Planned>()
    }
    .as_ref()
    .expect("a parsed component has a render plan");
    // Only a development stylesheet the module injects carries its source map.
    let stylesheet = if development.dev && validated.injects_stylesheet() {
        context.get::<MappedStylesheet>().as_deref()
    } else {
        stylesheet(context, development.dev)
    };
    // Upstream's `is_ignored` holds in a development build only.
    let ignores = match (context.get::<Parsed>(), context.get::<Lowered>()) {
        (Ok(component), Some(compiler_syntax_tree)) if development.dev => {
            Ignores::of_component(component, compiler_syntax_tree, context.source_text(), true)
        }
        _ => Ignores::default(),
    };
    let _p = measurement::phase(target.lower_phase());
    lower::lower_with_facts(
        lower::LoweringFacts {
            input: &input,
            res,
            an,
            plan,
            identity,
            validated,
            stylesheet,
            development,
            ignores: &ignores,
        },
        target,
        allocator,
    )
    .map_err(Rejection::from)
}

/// The scoped stylesheet a build shows: a development one keeps the rules it would empty.
fn stylesheet<'a>(context: &'a DocumentContext<'_>, dev: bool) -> Option<&'a str> {
    if dev {
        context.get::<DevelopmentStylesheet>().as_deref()
    } else {
        context.get::<ScopedStylesheet>().as_deref()
    }
}

/// The JavaScript module of one target, from any frontend's [`crate::CompileInput`], with the
/// default options.
///
/// # Errors
///
/// A [`Diagnostic`] for what the compiler rejects or the port does not handle yet.
pub fn compile_to_javascript(
    input: &crate::CompileInput<'_>,
    res: &rsvelte_svelte_semantic::resolve::Resolution,
    an: &rsvelte_svelte_semantic::analyze::Analysis,
    target: Target,
) -> Result<String, Diagnostic> {
    let plan = crate::render_plan::RenderPlan::build(input, res, false);
    rsvelte_typescript_tree::with_scratch_arena(|allocator| {
        let module = {
            let _p = measurement::phase(target.lower_phase());
            lower::lower_with_plan(input, res, an, target, &plan, allocator)?
        };
        let _p = measurement::phase("js.print");
        Ok(print::print_with(&module.program, module.layout()))
    })
}
