//! Upstream `compileModule`: a `.svelte.js` or `.svelte.ts` module, compiled by the component
//! pipeline as a component's module script with nothing else around it.

use oxc_span::SourceType;
use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::emitter::Emitter;
use rsvelte_kernel::performance::measurement;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::LineIndex;
use rsvelte_svelte_semantic::compiler_syntax_tree::{Children, CompilerSyntaxTreeBuilder};
use rsvelte_svelte_semantic::input::ComponentInput;
use rsvelte_svelte_semantic::resolve::{Resolution, resolve_module};
use rsvelte_svelte_semantic::warnings::module_warnings;
use rsvelte_typescript_compile::print;
use rsvelte_typescript_tree::{ProgramIdentifier, Tree};

use crate::computation::CompileConfiguration;
use crate::rejection::Rejection;
use crate::warnings::OPTIONS;
use crate::{CompileInput, Target, lower};

/// A module `compileModule` reads; a `.svelte.ts` one is read with its types. A declaration file
/// only describes a module, and nothing compiles it at runtime.
pub(crate) fn matches(document: &Document) -> bool {
    let path = &document.path;
    (path.ends_with(".svelte.js") || path.ends_with(".svelte.ts"))
        && !path.ends_with(".d.svelte.ts")
}

#[derive(Debug)]
pub struct CompileModule {
    pub target: Target,
    pub dev: bool,
}

impl Task for CompileModule {
    fn identifier(&self) -> &'static str {
        match (self.target, self.dev) {
            (Target::Client, false) => "svelte.compileModule/client",
            (Target::Server, false) => "svelte.compileModule/server",
            (Target::Client, true) => "svelte.compileModule/client-dev",
            (Target::Server, true) => "svelte.compileModule/server-dev",
        }
    }

    fn applies(&self, document: &Document) -> bool {
        matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        let compiled = (context.get::<ReadModule>().as_ref())
            .map_err(Clone::clone)
            .and_then(|read| {
                let experimental_async = (context.facet::<CompileConfiguration>())
                    .is_some_and(|configuration| configuration.experimental_async);
                let (target, dev) = (self.target, self.dev);
                compiled(
                    read,
                    context.document,
                    target,
                    dev,
                    experimental_async,
                    None,
                )
                .map_err(|rejection| rejection.diagnostic)
            });
        match compiled {
            Ok(module) => {
                out.file("js", module.javascript.out);
                out.diagnostics.extend(module.warnings);
            }
            Err(diagnostic) => out.diagnostics.push(diagnostic),
        }
    }
}

/// What every target and build of one module shares: its tree, its resolution and the warnings
/// upstream shows for it.
#[derive(Debug)]
pub(crate) struct Read {
    javascript: Tree,
    program: ProgramIdentifier,
    res: Resolution,
    warnings: Vec<Diagnostic>,
    /// How many of `warnings`, from the first, upstream emits before its analysis.
    pub(crate) warnings_before_analysis: usize,
}

/// # Errors
///
/// The parse error.
pub(crate) fn read(document: &Document, source_type: SourceType) -> Result<Read, Diagnostic> {
    let (javascript, program) = rsvelte_svelte_syntax::parse::parse_module(
        &document.text,
        source_type,
        |allocator, program, record| {
            if source_type.is_typescript() {
                erase::erase(allocator, program, record)
            } else {
                rsvelte_typescript_tree::Erased::default()
            }
        },
    )?;
    let res = resolve_module(&javascript, program);
    let found = module_warnings(&javascript, program, &res, &document.text, OPTIONS);
    let warnings = found.compiled().cloned().collect();
    Ok(Read {
        javascript,
        program,
        res,
        warnings,
        warnings_before_analysis: found.compiled_before_analysis(),
    })
}

#[derive(Debug)]
pub(crate) struct ReadModule;

impl Artifact for ReadModule {
    type Output = Result<Read, Diagnostic>;

    const NAME: &'static str = "svelte.compileModule.read";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        // A bundler strips a `.svelte.ts` module's types before upstream reads it, and upstream
        // reads what is left as a module, import or not.
        let source_type = if context.document.path.ends_with(".svelte.ts") {
            SourceType::ts().with_module(true)
        } else {
            SourceType::mjs()
        };
        read(context.document, source_type)
    }
}

/// One target's module and the warnings upstream shows for it.
pub(crate) struct Module {
    pub(crate) javascript: Emitter,
    pub(crate) warnings: Vec<Diagnostic>,
}

/// One target's module, printed, with its mappings to `document` when `lines` is given.
///
/// # Errors
///
/// What upstream rejects, or what this port does not lower yet.
pub(crate) fn compiled(
    read: &Read,
    document: &Document,
    target: Target,
    dev: bool,
    experimental_async: bool,
    lines: Option<&LineIndex>,
) -> Result<Module, Rejection> {
    let Read {
        javascript,
        program,
        res,
        warnings,
        ..
    } = read;
    let compiler_syntax_tree =
        CompilerSyntaxTreeBuilder::new(&document.text, 0, 0).finish(Children::default());
    let mut input = CompileInput::from(ComponentInput {
        javascript,
        instance: None,
        module: Some(*program),
        compiler_syntax_tree: &compiler_syntax_tree,
        style: None,
        filename: &document.path,
        given: document.given_name(),
        source_text: &document.text,
    });
    input.experimental_async = experimental_async;
    // Upstream names the file in the banner as the caller wrote it.
    let given = document.given_name();
    let basename = (given.rsplit_once(['/', '\\'])).map_or(given, |(_, name)| name);
    let banner = [
        "/* ",
        basename,
        " generated by Svelte v",
        crate::compiler::VERSION,
        " */\n",
    ];
    let emitted = rsvelte_typescript_tree::with_scratch_arena(|allocator| {
        let module = {
            let _p = measurement::phase(target.lower_phase());
            lower::lower_module(&input, res, target, dev, allocator)?
        };
        let _p = measurement::phase("js.print");
        Ok::<_, Rejection>(print::emit_after(
            &banner,
            &module.program,
            lines,
            module.layout(),
        ))
    })?;
    Ok(Module {
        javascript: emitted,
        warnings: warnings.clone(),
    })
}

mod erase;

#[cfg(test)]
mod tests;
