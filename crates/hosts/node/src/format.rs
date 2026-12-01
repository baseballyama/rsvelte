//! `format()` of `@rsvelte/rsvelte/format`: oxfmt's, with Svelte's formatter, and its result as
//! oxfmt's JavaScript `format()` returns it.

use napi_derive::napi;
use oxc_diagnostics::OxcDiagnostic;
use oxc_napi::OxcError;

/// The document formatted, or the text it was given and why it was not.
#[napi(object)]
pub struct Formatted {
    pub code: String,
    pub errors: Vec<OxcError>,
}

// oxc's `OxcError` has no `Debug`; its message is what tells two errors apart.
impl std::fmt::Debug for Formatted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let errors: Vec<&str> = self.errors.iter().map(|e| e.message.as_str()).collect();
        f.debug_struct("Formatted")
            .field("code", &self.code)
            .field("errors", &errors)
            .finish()
    }
}

/// Formats `source` as the file `file_name`; `options` is oxfmt's configuration as JSON text.
#[must_use]
pub fn format(file_name: &str, source: String, options: &str) -> Formatted {
    let formatted = serde_json::from_str(options)
        .map_err(|e| vec![OxcDiagnostic::error(format!("options: {e}"))])
        .and_then(|options| {
            rsvelte_command_line::format_document(file_name.as_ref(), &source, options)
        });
    match formatted {
        Ok(code) => Formatted {
            code,
            errors: Vec::new(),
        },
        Err(diagnostics) => Formatted {
            errors: OxcError::from_diagnostics(file_name, &source, diagnostics),
            code: source,
        },
    }
}
