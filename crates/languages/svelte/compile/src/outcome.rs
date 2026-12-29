//! What a compile gives a JavaScript host. Every value that crosses costs the host a call into its
//! engine, so the outcome is a few strings and not an object of objects.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::positions::LineIndex;

use crate::compiler::{Failure, Filename, compile_module_reported, compile_reported};
use crate::{CompileOptions, CompileResult, ModuleCompileOptions};

/// A component's compile: the code, its source map and the warnings as a JSON array, then the
/// stylesheet's code and source map if there is one. A compile error is its report alone.
#[must_use]
pub fn outcome(source: &str, options: &CompileOptions) -> Vec<String> {
    let filename = Filename::new(&options.filename, options.root_dir.as_deref());
    strings(source, filename, compile_reported(source, options))
}

/// A module's compile, as [`outcome`] gives a component's.
#[must_use]
pub fn module_outcome(source: &str, options: &ModuleCompileOptions) -> Vec<String> {
    let filename = Filename::new(&options.filename, options.root_dir.as_deref());
    strings(source, filename, compile_module_reported(source, options))
}

fn strings(
    source: &str,
    filename: Filename<'_>,
    result: Result<CompileResult, Failure>,
) -> Vec<String> {
    match result {
        Ok(CompileResult {
            js: javascript,
            css: stylesheet,
            warnings,
        }) => {
            let warnings = reports(source, filename, &warnings);
            let mut strings = vec![javascript.code, javascript.map, warnings];
            strings.extend(
                stylesheet
                    .into_iter()
                    .flat_map(|stylesheet| [stylesheet.code, stylesheet.map]),
            );
            strings
        }
        Err(Failure { diagnostic, parsed }) => {
            let before = if parsed {
                stopped_before(&diagnostic.code)
            } else {
                Some("runes")
            };
            let mut json = StructuredDataWriter::new(false);
            let named = filename.reported(before.is_none());
            let lines = LineIndex::new(source);
            write(&mut json, &lines, named.as_deref(), &diagnostic);
            if let Some(callback) = before {
                json.key("before").write_string(callback);
            }
            json.end_object();
            vec![json.finish()]
        }
    }
}

/// The first of the `runes` and `css` functions that the official compiler has not asked when it
/// raises the error `code` on a parsed source, which is also before it drops `rootDir` from the
/// filename. Its scopes raise the first errors, then its check of `$` names.
fn stopped_before(code: &str) -> Option<&'static str> {
    match code {
        "declaration_duplicate" | "dollar_binding_invalid" | "dollar_prefix_invalid" => {
            Some("runes")
        }
        "global_reference_invalid"
        | "store_invalid_subscription"
        | "store_invalid_scoped_subscription"
        | "store_invalid_subscription_module" => Some("css"),
        _ => None,
    }
}

/// A diagnostic as JSON, its ends as the official compiler counts them.
#[must_use]
pub fn report(source: &str, diagnostic: &Diagnostic) -> String {
    let mut json = StructuredDataWriter::new(false);
    write(&mut json, &LineIndex::new(source), None, diagnostic);
    json.end_object();
    json.finish()
}

fn reports(source: &str, filename: Filename<'_>, diagnostics: &[Diagnostic]) -> String {
    if diagnostics.is_empty() {
        return "[]".to_owned();
    }
    let lines = LineIndex::new(source);
    let adjusted = filename.reported(true);
    // The official compiler warns of this one as it checks the `$` names, before it drops
    // `rootDir`.
    let unadjusted = filename.reported(false);
    let mut json = StructuredDataWriter::new(false);
    json.begin_array();
    for diagnostic in diagnostics {
        let named = if diagnostic.code == "store_rune_conflict" {
            &unadjusted
        } else {
            &adjusted
        };
        write(&mut json, &lines, named.as_deref(), diagnostic);
        json.end_object();
    }
    json.end_array();
    json.finish()
}

/// Opens the object of `diagnostic` and writes its fields: the caller closes it.
fn write(
    json: &mut StructuredDataWriter,
    lines: &LineIndex,
    filename: Option<&str>,
    diagnostic: &Diagnostic,
) {
    json.begin_object()
        .key("code")
        .write_string(&diagnostic.code)
        .key("message")
        .write_string(&diagnostic.message);
    if let Some(filename) = filename {
        json.key("filename").write_string(filename);
    }
    for (key, byte) in [
        ("start", diagnostic.span.start_offset),
        ("end", diagnostic.span.end_offset),
    ] {
        let at = lines.line_column(byte);
        json.key(key)
            .begin_object()
            .key("line")
            .write_number(at.line)
            .key("column")
            .write_number(at.column)
            .key("character")
            .write_number(at.character)
            .end_object();
    }
}

#[cfg(test)]
mod tests;
