//! The compiler's warnings, as `compile` returns them: runes mode, `svelte-ignore` applied.

use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineColumn, LineIndex};
use rsvelte_svelte_semantic::warnings::{self, Options, Phase};
use rsvelte_svelte_semantic::{Analyzed, Lowered, Resolved};
use rsvelte_svelte_syntax::Parsed;

use crate::Target;
use crate::computation::CompileConfiguration;
use crate::rejection::Rejection;

/// `warnings.json`: what `compile(source, { runes: true })` returns as `warnings`.
#[derive(Debug)]
pub struct Warn;

/// The options this crate compiles with.
pub(crate) const OPTIONS: Options = Options {
    runes: Some(true),
    custom_element: false,
    server: false,
    experimental_async: false,
};

/// The warnings `compile` shows.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    client: Listed,
    /// The server's, only where the target changes them.
    server: Option<Listed>,
}

/// One target's warnings.
#[derive(Debug, Default)]
struct Listed {
    warnings: Vec<Diagnostic>,
    /// How many of them, from the first, the compiler emits before its analysis.
    before_analysis: usize,
}

impl Listed {
    fn of(found: &warnings::CompileWarnings) -> Self {
        Self {
            warnings: found.compiled().cloned().collect(),
            before_analysis: found.compiled_before_analysis(),
        }
    }
}

impl Shown {
    const fn listed(&self, target: Target) -> &Listed {
        match (target, &self.server) {
            (Target::Server, Some(server)) => server,
            _ => &self.client,
        }
    }

    pub(crate) fn of(&self, target: Target) -> &[Diagnostic] {
        &self.listed(target).warnings
    }

    /// How many of [`Self::of`], from the first, the compiler emits before its analysis.
    pub(crate) const fn before_analysis(&self, target: Target) -> usize {
        self.listed(target).before_analysis
    }
}

/// What `compile` reports besides its output: the warnings it shows, or the error that stops it.
#[derive(Debug)]
pub(crate) struct Warned;

impl Artifact for Warned {
    type Output = Result<Shown, Rejection>;

    const NAME: &'static str = "svelte.compile.warnings";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let component = (context.get::<Parsed>().as_ref())
            .map_err(|error| Rejection::parsing((**error).clone()))?;
        let Some(resolution) = context.get::<Resolved>().as_ref() else {
            return Ok(Shown::default());
        };
        // The compile fails at parse time, before any warning.
        if let Some(error) = rsvelte_svelte_semantic::javascript_error::parse_error(resolution) {
            return Err(Rejection::parsing(error));
        }
        let Some(compiler_syntax_tree) = context.get::<Lowered>().as_ref() else {
            return Ok(Shown::default());
        };
        let analysis = if component.style.is_some() {
            context.get::<Analyzed>().as_ref()
        } else {
            None
        };
        let document = context.document;
        let experimental_async = context
            .facet::<CompileConfiguration>()
            .is_some_and(|configuration| configuration.experimental_async);
        let find = |server| {
            warnings::warnings(
                component,
                compiler_syntax_tree,
                resolution,
                analysis,
                context.source_text(),
                // The suggested import is named as the component, after the file as written; the
                // official compiler names a source without a name `Self`.
                (document.path != crate::UNKNOWN_FILENAME).then(|| document.given_name()),
                Options {
                    custom_element: crate::computation::custom_element_option(context),
                    server,
                    experimental_async,
                    ..OPTIONS
                },
            )
        };
        let found = find(false);
        if let Some((raised, error)) = found.first_raised_error(component, experimental_async) {
            return Err(match raised.phase {
                Phase::Parse | Phase::Scopes => Rejection::parsing(error),
                _ => error.into(),
            });
        }
        Ok(Shown {
            client: Listed::of(&found),
            server: (found.by_target).then(|| Listed::of(&find(true))),
        })
    }
}

impl Task for Warn {
    fn identifier(&self) -> &'static str {
        "svelte.compile.warnings"
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        match context.get::<Warned>() {
            Ok(shown) => match shown.of(Target::Client) {
                [] => {}
                shown => out.file(
                    "warnings.json",
                    json(shown, context.lines(LineBreaks::Newline)),
                ),
            },
            Err(rejection) => out.diagnostics.push(rejection.diagnostic.clone()),
        }
    }
}

/// `[{ code, message, start, end }]` with `{ line, column, character }` positions, as the
/// compiler's `Warning`s serialize.
fn json(found: &[Diagnostic], index: &LineIndex) -> String {
    let mut w = StructuredDataWriter::new(true);
    w.begin_array();
    for d in found {
        w.begin_object()
            .key("code")
            .write_string(&d.code)
            .key("message")
            .write_string(&d.message)
            .key("start");
        position(&mut w, &index.line_column(d.span.start_offset));
        w.key("end");
        position(&mut w, &index.line_column(d.span.end_offset));
        w.end_object();
    }
    w.end_array();
    w.finish()
}

fn position(w: &mut StructuredDataWriter, at: &LineColumn) {
    w.begin_object()
        .key("line")
        .write_number(at.line)
        .key("column")
        .write_number(at.column)
        .key("character")
        .write_number(at.character)
        .end_object();
}
