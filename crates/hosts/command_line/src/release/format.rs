//! `rsvelte format`: oxfmt's native formatters, with Svelte files formatted natively where
//! oxfmt would call Prettier.

use std::path::Path;
use std::process::ExitCode;

use oxc_diagnostics::OxcDiagnostic;
use oxfmt::HostFormatters;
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
    rsvelte_oxc_extension::format::hosts(tailwind::Tailwind::default())
        .with_config_loader(super::node_configuration::Node)
}

mod tailwind;
