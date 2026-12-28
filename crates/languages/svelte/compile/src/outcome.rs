//! What a compile gives a JavaScript host. Every value that crosses costs the host a call into its
//! engine, so the outcome is a few strings and not an object of objects.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::positions::LineIndex;

use crate::CompileResult;

/// The code, its source map and the warnings as a JSON array, then the stylesheet's code and source
/// map if there is one. A compile error is its report alone.
#[must_use]
pub fn outcome(source: &str, result: Result<CompileResult, Diagnostic>) -> Vec<String> {
    match result {
        Ok(CompileResult {
            js: javascript,
            css: stylesheet,
            warnings,
        }) => {
            let mut strings = vec![javascript.code, javascript.map, reports(source, &warnings)];
            strings.extend(
                stylesheet
                    .into_iter()
                    .flat_map(|stylesheet| [stylesheet.code, stylesheet.map]),
            );
            strings
        }
        Err(error) => vec![report(source, &error)],
    }
}

/// A diagnostic as JSON, its ends as the official compiler counts them.
#[must_use]
pub fn report(source: &str, diagnostic: &Diagnostic) -> String {
    let mut json = StructuredDataWriter::new(false);
    write(&mut json, &LineIndex::new(source), diagnostic);
    json.finish()
}

fn reports(source: &str, diagnostics: &[Diagnostic]) -> String {
    if diagnostics.is_empty() {
        return "[]".to_owned();
    }
    let lines = LineIndex::new(source);
    let mut json = StructuredDataWriter::new(false);
    json.begin_array();
    for diagnostic in diagnostics {
        write(&mut json, &lines, diagnostic);
    }
    json.end_array();
    json.finish()
}

fn write(json: &mut StructuredDataWriter, lines: &LineIndex, diagnostic: &Diagnostic) {
    json.begin_object()
        .key("code")
        .write_string(&diagnostic.code)
        .key("message")
        .write_string(&diagnostic.message);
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
    json.end_object();
}

#[cfg(test)]
mod tests;
