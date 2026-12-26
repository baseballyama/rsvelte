//! `rsvelte lint`: oxlint, with Svelte files linted natively where oxlint sees only their scripts.

use std::io::BufWriter;
use std::path::Path;
use std::process::{ExitCode, Termination};
use std::sync::Arc;

use oxc_diagnostics::OxcDiagnostic;
use oxc_linter::HostPlugin;

mod javascript_plugins;
pub(super) use javascript_plugins::external_linter;

/// Runs oxlint's command line over `arguments`, the words after `lint`.
pub(crate) fn lint(arguments: &[String]) -> ExitCode {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let command = match oxlint::cli::lint_command()
        .run_inner(bpaf::Args::from(arguments.as_slice()).set_name("rsvelte lint"))
    {
        Ok(command) => command,
        Err(failure) => {
            failure.print_message(100);
            return ExitCode::from(u8::try_from(failure.exit_code()).unwrap_or(2));
        }
    };
    // oxfmt's, which sets up tracing as oxlint's does: each tool guards only its own, and
    // `rsvelte format lint` runs both in one process.
    oxfmt::cli::init_tracing();
    super::init_global_pool(command.misc_options.threads);
    let mut stdout = BufWriter::new(std::io::stdout());
    let mut stderr = BufWriter::new(std::io::stderr());
    let svelte = svelte();
    oxlint::cli::CliRunner::new(command, Some(external_linter(&svelte)))
        .with_hosts(vec![svelte])
        .with_host_config_loader(super::node_configuration::Node)
        .run(&mut stdout, &mut stderr)
        .report()
}

/// The Svelte rules, which read the files around each document.
pub(super) fn svelte() -> Arc<HostPlugin> {
    rsvelte_oxc_extension::lint::svelte(|registry| {
        rsvelte_svelte_lint::project::register_file_system(registry);
        crate::imports::register(registry);
    })
}

/// Lints `text` as the file `path` with `configuration`, the text of an `.oxlintrc.json`, and
/// returns the JSON array `rsvelte lint --format json` prints as its `diagnostics`.
///
/// The paths of `jsPlugins` start from the current directory.
///
/// # Errors
///
/// The configuration does not parse, names a rule or option the linter does not know, or names a JS
/// plugin that does not load.
pub fn lint_document(
    path: &Path,
    text: &str,
    configuration: &str,
) -> Result<String, OxcDiagnostic> {
    let cwd = std::env::current_dir()
        .map_err(|e| OxcDiagnostic::error(format!("current directory: {e}")))?;
    let svelte = svelte();
    let external = external_linter(&svelte);
    rsvelte_oxc_extension::lint::lint_document(
        path,
        text,
        configuration,
        &cwd,
        svelte,
        Some(external),
    )
}
