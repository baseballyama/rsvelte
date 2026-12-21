//! `rsvelte format`: oxfmt's native formatters, with Svelte files formatted natively where
//! oxfmt would call Prettier.

use std::any::Any;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use oxc_diagnostics::OxcDiagnostic;
use oxfmt::oxfmtrc::SortTailwindcssUserConfig;
use oxfmt::{HostFormatter, HostFormatters, HostedFile, Language};
use rsvelte_kernel::performance::stack;
use rsvelte_kernel::source::positions::LineIndex;
use serde_json::Value;

/// Runs oxfmt's command line over `arguments`, the words after `format`.
pub(crate) fn format(arguments: &[String]) -> ExitCode {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let command = match oxfmt::cli::format_command()
        .run_inner(bpaf::Args::from(arguments.as_slice()).set_name("rsvelte format"))
    {
        Ok(command) => command,
        Err(failure) => {
            failure.print_message(100);
            return ExitCode::from(u8::try_from(failure.exit_code()).unwrap_or(2));
        }
    };
    oxfmt::cli::init_tracing();
    super::init_global_pool(command.runtime_options.threads);
    let result = oxfmt::cli::WalkRunner::new(command)
        .with_hosts(hosts())
        .run();
    ExitCode::from(result.exit_code())
}

/// One document formatted as oxfmt's JavaScript `format()` formats it, with what `rsvelte format`
/// adds: `options` is its configuration as JSON, and a relative path resolves against the current
/// directory.
///
/// # Errors
/// oxfmt's errors for the document.
pub fn format_document(
    path: &Path,
    text: &str,
    options: Value,
) -> Result<String, Vec<OxcDiagnostic>> {
    let cwd = std::env::current_dir()
        .map_err(|e| vec![OxcDiagnostic::error(format!("current directory: {e}"))])?;
    oxfmt::document::format_with_options(path, text, options, &cwd, hosts())
}

/// What `rsvelte format` adds to oxfmt: the Svelte formatter, the project's Tailwind CSS sorter
/// and `node` for JavaScript and TypeScript configurations.
pub(super) fn hosts() -> HostFormatters {
    let tailwind = tailwind::Tailwind::default();
    HostFormatters::default()
        .with(Language::Svelte, Svelte(tailwind.clone()))
        .with_tailwind_sorter(tailwind)
        .with_config_loader(super::node_configuration::Node)
}

struct Svelte(tailwind::Tailwind);

impl HostFormatter for Svelte {
    fn format(&self, source_text: &str, file: &HostedFile<'_>) -> Result<String, String> {
        let mut options = options::svelte(file.config)?;
        let javascript = file.javascript;
        options.print_width = usize::from(javascript.line_width.value());
        options.sort_imports.clone_from(&javascript.sort_imports);
        options.jsdoc.clone_from(&javascript.jsdoc);
        if let Some(sort) = &javascript.sort_tailwindcss {
            let preserve_duplicates = match &file.config.sort_tailwindcss {
                Some(SortTailwindcssUserConfig::Object(tailwind)) => {
                    tailwind.preserve_duplicates == Some(true)
                }
                _ => false,
            };
            let sorter = tailwind::ForFile {
                tailwind: self.0.clone(),
                options: file.sorter_options(),
            };
            options.tailwind = Some(rsvelte_svelte_format::tailwind::Tailwind::new(
                Arc::clone(sort),
                preserve_duplicates,
                Arc::new(sorter),
            ));
        }
        if let Some(name) = rsvelte_svelte_format::unported(&options) {
            return Err(unprinted(&format!("this `{name}` value")));
        }
        // oxfmt's workers do not catch a panic, and a thread outside them, such as a document API
        // caller's, may lack the stack oxc's passes need for deeply nested text.
        let formatted = std::panic::catch_unwind(AssertUnwindSafe(|| {
            stack::for_text(source_text.len(), || {
                rsvelte_svelte_format::format(source_text, &options)
            })
        }))
        .map_err(|panic| format!("the Svelte formatter panicked: {}", panic_message(&*panic)))?;
        formatted.map_err(|diagnostic| {
            let at = LineIndex::new(source_text).line_column(diagnostic.span.start_offset);
            format!("{} ({}:{})", diagnostic.message, at.line, at.column + 1)
        })
    }
}

fn unprinted(what: &str) -> String {
    format!("the Svelte formatter does not print {what} yet")
}

fn panic_message(panic: &(dyn Any + Send)) -> &str {
    (panic.downcast_ref::<String>().map(String::as_str))
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("a payload that is not a string")
}

mod options;
mod tailwind;

#[cfg(test)]
mod tests;
