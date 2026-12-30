//! Cached artifacts and plugin registration.

use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_svelte_syntax::{Parsed, fully_parsed, syntax_tree};

use crate::renderer::Rendered;
use crate::{analyze, compiler_syntax_tree, input, resolve};

#[derive(Debug)]
pub struct Resolved;

impl Artifact for Resolved {
    /// `None` when the document did not parse; the parse error is on [`Parsed`].
    type Output = Option<resolve::Resolution>;

    const NAME: &'static str = "svelte.resolve";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let c = context.get::<Parsed>().as_ref().ok()?;
        let compiler_syntax_tree = context.get::<Lowered>().as_ref()?;
        Some(resolve_component(c, compiler_syntax_tree))
    }
}

/// [`Resolved`] of a component read another way, whose template `compiler_syntax_tree` lowers.
#[must_use]
pub fn resolve_component(
    c: &syntax_tree::Component,
    compiler_syntax_tree: &compiler_syntax_tree::CompilerSyntaxTree,
) -> resolve::Resolution {
    resolve::resolve(
        &c.javascript,
        c.instance.as_ref().map(|s| s.program),
        c.module.as_ref().map(|s| s.program),
        compiler_syntax_tree,
    )
}

/// [`resolve_component`] of a component that is not the database's [`Parsed`] one: it lowers the
/// template itself.
#[must_use]
pub fn resolve_alone(c: &syntax_tree::Component, source_text: &str) -> resolve::Resolution {
    resolve_component(c, &compiler_syntax_tree::lower(c, source_text))
}

#[derive(Debug)]
pub struct Lowered;

impl Artifact for Lowered {
    /// `None` when the document did not parse.
    type Output = Option<compiler_syntax_tree::CompilerSyntaxTree>;

    const NAME: &'static str = "svelte.compiler_syntax_tree";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let c = context.get::<Parsed>().as_ref().ok()?;
        let custom = context.get::<Rendered>().module().is_some();
        Some(compiler_syntax_tree::lower_for(
            c,
            context.source_text(),
            custom,
        ))
    }
}

#[derive(Debug)]
pub struct Analyzed;

impl Artifact for Analyzed {
    /// `None` when the document did not fully parse; the error is from [`fully_parsed`].
    type Output = Option<analyze::Analysis>;

    const NAME: &'static str = "svelte.analyze";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let input = component_input(context)?;
        let res = context.get::<Resolved>().as_ref()?;
        Some(analyze::analyze(&input, res))
    }
}

/// The compiler's warnings and analysis errors, without generating code, as eslint-plugin-svelte
/// compiles a component without a `compilerOptions.runes`.
#[derive(Debug)]
pub struct Warned;

impl Artifact for Warned {
    /// `None` when the document did not parse.
    type Output = Option<crate::warnings::CompileWarnings>;

    const NAME: &'static str = "svelte.warnings";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        linting_warnings(context, None, false)
    }
}

/// The compiler's warnings and analysis errors as eslint-plugin-svelte compiles the component,
/// with the `runes` and `experimental.async` options given; `None` when the document did not parse.
#[must_use]
pub fn linting_warnings(
    context: &DocumentContext<'_>,
    runes: Option<bool>,
    experimental_async: bool,
) -> Option<crate::warnings::CompileWarnings> {
    let c = context.get::<Parsed>().as_ref().ok()?;
    let compiler_syntax_tree = context.get::<Lowered>().as_ref()?;
    let res = context.get::<Resolved>().as_ref()?;
    // Only the style sheet's selectors need the analysis.
    let analysis = if c.style.is_some() {
        context.get::<Analyzed>().as_ref()
    } else {
        None
    };
    Some(crate::warnings::warnings(
        c,
        compiler_syntax_tree,
        res,
        analysis,
        context.source_text(),
        // eslint-plugin-svelte compiles without a filename.
        None,
        crate::warnings::Options {
            experimental_async,
            ..crate::warnings::Options::linting(c, context.source_text(), runes)
        },
    ))
}

/// What the compiler reads of a Svelte component: its script from [`Parsed`], its template from
/// [`Lowered`]. `None` when the document did not fully parse, its style sheet included.
#[must_use]
pub fn component_input<'a>(context: &'a DocumentContext<'_>) -> Option<input::ComponentInput<'a>> {
    let c = fully_parsed(context).ok()?;
    let compiler_syntax_tree = context.get::<Lowered>().as_ref()?;
    let document = context.document;
    Some(input::ComponentInput {
        given: document.given_name(),
        ..input::ComponentInput::new(
            c,
            compiler_syntax_tree,
            context.source_text(),
            &document.path,
        )
    })
}

pub static PLUGIN: Plugin = Plugin {
    identifier: "svelte.semantic",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[Dependency {
        identifier: "svelte.syntax",
        requirement: concat!("=", env!("CARGO_PKG_VERSION")),
    }],
};

pub fn register(reg: &mut Registry) {
    reg.plugin(&PLUGIN);
    rsvelte_svelte_syntax::register(reg);
    reg.artifact::<Resolved>()
        .artifact::<Rendered>()
        .artifact::<Lowered>()
        .artifact::<Analyzed>()
        .artifact::<Warned>();
}
