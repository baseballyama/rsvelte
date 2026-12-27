//! `format()` of `@rsvelte/rsvelte/format` and `lint()` of `@rsvelte/rsvelte/lint` in a browser.
//!
//! Each returns, as JSON, what the Node.js addon returns.

use std::path::Path;

use oxc_diagnostics::{NamedSource, OxcDiagnostic, Severity};
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_oxc_extension::format::WithoutTailwind;
use wasm_bindgen::prelude::*;

/// A page has no current directory: a relative path starts here.
const DIRECTORY: &str = "/";

/// Formats `source` as the file `file_name`; `options` is oxfmt's configuration as JSON text.
/// `{ code, errors }`, with the text it was given as `code` when there are errors.
#[wasm_bindgen]
#[must_use]
pub fn format(file_name: &str, source: &str, options: &str) -> String {
    let formatted = serde_json::from_str(options)
        .map_err(|e| vec![OxcDiagnostic::error(format!("options: {e}"))])
        .and_then(|options| {
            oxfmt::document::format_with_options(
                Path::new(file_name),
                source,
                options,
                Path::new(DIRECTORY),
                rsvelte_oxc_extension::format::hosts(WithoutTailwind),
            )
        });
    let (code, errors) = match &formatted {
        Ok(code) => (code.as_str(), &[][..]),
        Err(errors) => (source, errors.as_slice()),
    };
    let mut json = StructuredDataWriter::new(false);
    json.begin_object().key("code").write_string(code);
    json.key("errors").begin_array();
    let named = NamedSource::new(file_name, source);
    for error in errors {
        report(&mut json, &named, error);
    }
    json.end_array().end_object();
    json.finish()
}

/// Lints `source` as the file `file_name` with `configuration`, the text of an `.oxlintrc.json`.
///
/// # Errors
/// The configuration does not parse, names a rule or option the linter does not know, or names a JS
/// plugin, which needs Node.js.
#[wasm_bindgen]
pub fn lint(file_name: &str, source: &str, configuration: &str) -> Result<String, JsError> {
    let svelte =
        rsvelte_oxc_extension::lint::svelte(rsvelte_svelte_lint::project::register_without_files);
    rsvelte_oxc_extension::lint::lint_document(
        Path::new(file_name),
        source,
        configuration,
        Path::new(DIRECTORY),
        svelte,
        None,
    )
    .map_err(|error| JsError::new(&error.to_string()))
}

/// `error` as oxc's JavaScript APIs give one.
fn report(
    json: &mut StructuredDataWriter,
    source: &NamedSource<&str, &str>,
    error: &OxcDiagnostic,
) {
    let severity = match error.severity {
        Severity::Error => "Error",
        Severity::Warning => "Warning",
        Severity::Advice => "Advice",
    };
    json.begin_object()
        .key("severity")
        .write_string(severity)
        .key("message")
        .write_string(&error.message)
        .key("labels")
        .begin_array();
    for label in &error.labels {
        json.begin_object().key("message");
        text(json, label.label());
        json.key("start")
            .write_number(label.offset())
            .key("end")
            .write_number(label.offset() + label.len())
            .end_object();
    }
    json.end_array().key("helpMessage");
    text(json, error.help.as_deref());
    json.key("codeframe")
        .write_string(&error.clone().render_with_source_code(source))
        .key("code");
    if error.code.is_some() {
        json.begin_object().key("scope");
        text(json, error.code.scope.as_deref());
        json.key("name");
        text(json, error.code.number.as_deref());
        json.end_object();
    } else {
        json.null();
    }
    json.end_object();
}

fn text(json: &mut StructuredDataWriter, value: Option<&str>) {
    match value {
        Some(value) => json.write_string(value),
        None => json.null(),
    };
}
