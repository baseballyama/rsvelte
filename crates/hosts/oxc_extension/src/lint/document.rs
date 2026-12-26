//! One document linted in memory, as `rsvelte lint --format json` lints the file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use oxc_allocator::Allocator;
use oxc_diagnostics::{DiagnosticService, JSONReportHandler, OxcDiagnostic};
use oxc_linter::{
    ConfigStore, ConfigStoreBuilder, ExternalLinter, ExternalPluginStore, HostPlugin, LintOptions,
    LintRunnerBuilder, LintServiceOptions, Linter, Oxlintrc, RuntimeFileSystem,
};
use oxc_parser::Source;
use oxc_span::SourceType;
use rustc_hash::FxHashMap;

/// Lints `text` as the file `path` with `configuration`, the text of an `.oxlintrc.json`, and
/// returns the JSON array `rsvelte lint --format json` prints as its `diagnostics`.
///
/// The paths of `jsPlugins` start from `cwd`, and `external` runs them. `svelte` is the plugin
/// [`super::svelte`] makes.
///
/// # Errors
///
/// The configuration does not parse, names a rule or option the linter does not know, or names a JS
/// plugin that does not load, as every one does without `external`.
pub fn lint_document(
    path: &Path,
    text: &str,
    configuration: &str,
    cwd: &Path,
    svelte: Arc<HostPlugin>,
    external: Option<ExternalLinter>,
) -> Result<String, OxcDiagnostic> {
    let mut oxlintrc = Oxlintrc::from_string(configuration)?;
    // As oxlint, which turns on its default plugins when a configuration names none.
    oxlintrc.plugins.get_or_insert_with(Default::default);
    oxlintrc.set_config_dir(cwd);
    let mut plugins = ExternalPluginStore::new(true);
    plugins.register_host_plugin(svelte);
    let config =
        ConfigStoreBuilder::from_oxlintrc(false, oxlintrc, external.as_ref(), &mut plugins, None)
            .and_then(|builder| builder.build(&mut plugins))
            .map_err(|e| OxcDiagnostic::error(format!("Failed to build configuration: {e}")))?;
    let external = external.filter(|_| !plugins.is_empty());
    if let Some(external) = &external {
        plugins
            .setup_rule_configs(cwd.to_string_lossy().into_owned(), None, external)
            .map_err(OxcDiagnostic::error)?;
    }
    let store = ConfigStore::new(config, FxHashMap::default(), plugins);
    let report_unused_directives =
        (store.report_unused_disable_directives()).filter(|severity| severity.is_warn_deny());
    let linter = Linter::new(LintOptions::default(), store, external)
        .with_report_unused_directives(report_unused_directives);
    let runner = LintRunnerBuilder::new(LintServiceOptions::new(cwd.to_path_buf()), linter)
        .with_type_aware(false)
        .build()
        .map_err(OxcDiagnostic::error)?;
    let file = Document {
        path: path.to_path_buf(),
        text,
    };
    let messages = runner
        .run_source(&[Arc::from(path.as_os_str())], &file)
        .map_err(OxcDiagnostic::error)?;
    let diagnostics = messages.into_iter().map(|message| message.error).collect();
    let mut json = String::from("[");
    for (i, diagnostic) in DiagnosticService::wrap_diagnostics(cwd, path, text, diagnostics)
        .iter()
        .enumerate()
    {
        if i > 0 {
            json.push(',');
        }
        JSONReportHandler::new()
            .render_report(&mut json, diagnostic.as_ref())
            .map_err(|e| OxcDiagnostic::error(e.to_string()))?;
    }
    json.push(']');
    Ok(json)
}

/// The one file the linter reads, which is not on disk.
struct Document<'t> {
    path: PathBuf,
    text: &'t str,
}

impl RuntimeFileSystem for Document<'_> {
    fn read_source<'a>(
        &self,
        path: &Path,
        source_type: SourceType,
        allocator: &'a Allocator,
    ) -> Result<Source<'a>, std::io::Error> {
        if path == self.path {
            Ok(Source::from_str(self.text, source_type, allocator))
        } else {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        }
    }

    fn write_file(&self, _path: &Path, _content: &str) -> Result<(), std::io::Error> {
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }
}

#[cfg(test)]
mod tests;
