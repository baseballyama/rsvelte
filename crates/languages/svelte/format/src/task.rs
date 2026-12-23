use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::Component;
use rsvelte_typescript_semantic::semantic::Semantic;

use crate::Options;
use crate::tailwind::Tailwind;

static PLUGIN: Plugin = Plugin {
    identifier: "svelte.format",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[
        Dependency {
            identifier: "svelte.syntax",
            requirement: concat!("=", env!("CARGO_PKG_VERSION")),
        },
        Dependency {
            identifier: "svelte.semantic",
            requirement: concat!("=", env!("CARGO_PKG_VERSION")),
        },
    ],
};

pub fn register(registry: &mut Registry) {
    register_with_options(registry, Options::default());
}

pub(crate) fn register_with_options(registry: &mut Registry, options: Options) {
    registry.plugin(&PLUGIN);
    rsvelte_svelte_semantic::register(registry);
    registry.task(Format {
        identifier: TASK,
        options,
    });
}

/// Adds the task `identifier`, which formats each component with `options`, beside the one
/// [`register`] adds.
pub fn register_variant(registry: &mut Registry, identifier: &'static str, options: Options) {
    registry.task(Format {
        identifier,
        options,
    });
}

/// The identifier of the task that formats each component.
pub const TASK: &str = "svelte.format/default";

#[derive(Debug)]
pub(crate) struct Format {
    identifier: &'static str,
    options: Options,
}

impl Task for Format {
    fn identifier(&self) -> &'static str {
        self.identifier
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        // The analysis writes its ids into the tree it reads, so the formatter's analysis of each
        // part apart needs a tree no other task shares.
        match format(context.source_text(), &self.options) {
            Ok(text) => out.file("svelte", text),
            Err(diagnostic) => out.diagnostics.push(diagnostic),
        }
    }
}

/// Formats a component as prettier with prettier-plugin-svelte and `options` does.
///
/// # Errors
///
/// The parse error, or the first construct the formatter does not handle yet.
pub fn format(source_text: &str, options: &Options) -> Result<String, Diagnostic> {
    let mut component = crate::printer::parsed(source_text)?;
    // The plugin sorts the classes of the tree it parsed, and prints the sorted tree.
    let sorted = match &options.tailwind {
        Some(tailwind) => crate::tailwind::sorted(&component, source_text, tailwind)
            .map_err(|error| Diagnostic::error("format_tailwind", error, Span::new(0, 0)))?,
        None => None,
    };
    let source_text = match &sorted {
        Some(sorted) => {
            component = crate::printer::parsed(sorted)?;
            sorted
        }
        None => source_text,
    };
    let formatted = formatted(&component, source_text, options, &rejected(&component)?)?;
    (options.tailwind.as_ref().and_then(Tailwind::take_failure)).map_or(Ok(formatted), |error| {
        Err(Diagnostic::error("format_tailwind", error, Span::new(0, 0)))
    })
}

/// The errors a module rejects, which the plugin's parser of a script may throw on; or the error
/// Svelte's parser raises outside the scripts, which the plugin throws. Each parser reads its own
/// part: the plugin's a script, Svelte's an expression of the template.
fn rejected(c: &Component) -> Result<Vec<rsvelte_typescript_tree::SyntaxError>, Diagnostic> {
    let parts = Semantic::of_each_part(&c.javascript);
    rsvelte_svelte_semantic::javascript_error::parse_error_outside_scripts(c, &parts)
        .map_or_else(|| Ok(crate::printer::module_syntax_errors(&parts)), Err)
}

fn formatted(
    component: &Component,
    source_text: &str,
    options: &Options,
    rejected: &[rsvelte_typescript_tree::SyntaxError],
) -> Result<String, Diagnostic> {
    crate::printer::print_component(component, source_text, options, rejected)
        .map_err(|u| u.diagnostic("format_unsupported", Some("the formatter")))
}

#[cfg(test)]
mod tests;
