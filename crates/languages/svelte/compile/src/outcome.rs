//! What a compile gives a JavaScript host. Every value that crosses costs the host a call into its
//! engine, so the outcome is a few strings and not an object of objects.

use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::positions::LineIndex;

use crate::compiler::{
    ComponentSets, Filename, Reported, compile_module_reported, compile_reported,
};
use crate::rejection::{Reached, Rejection};
use crate::{CompileOptions, CompileResult, ModuleCompileOptions};

/// A component's compile as strings.
///
/// They are the code, its source map, the warnings as a JSON array and the options its
/// `<svelte:options>` sets, then the stylesheet's code and source map if there is one. A compile
/// error is its report alone.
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
    result: Result<Reported, Rejection>,
) -> Vec<String> {
    match result {
        Ok(Reported {
            result:
                CompileResult {
                    js: javascript,
                    css: stylesheet,
                    warnings,
                },
            warnings_before_analysis,
            component_sets,
        }) => {
            let warnings = reports(source, filename, &warnings, warnings_before_analysis);
            let sets = sets(component_sets);
            let mut strings = vec![javascript.code, javascript.map, warnings, sets];
            strings.extend(
                stylesheet
                    .into_iter()
                    .flat_map(|stylesheet| [stylesheet.code, stylesheet.map]),
            );
            strings
        }
        Err(Rejection {
            reached,
            diagnostic,
        }) => {
            let mut json = StructuredDataWriter::new(false);
            let named = filename.reported(reached == Reached::Analysis);
            write(
                &mut json,
                &LineIndex::new(source),
                named.as_deref(),
                &diagnostic,
            );
            // The first of the `runes` and `css` functions that the official compiler had not
            // asked.
            match reached {
                Reached::Scopes => json.key("before").write_string("runes"),
                Reached::Names => json.key("before").write_string("css"),
                Reached::Analysis => &mut json,
            };
            json.end_object();
            vec![json.finish()]
        }
    }
}

/// The names of the options a component sets, separated by spaces.
fn sets(component: ComponentSets) -> String {
    match (component.stylesheet, component.runes) {
        (false, false) => "",
        (true, false) => "css",
        (false, true) => "runes",
        (true, true) => "css runes",
    }
    .to_owned()
}

/// A diagnostic as JSON, its ends as the official compiler counts them.
#[must_use]
pub fn report(source: &str, diagnostic: &Diagnostic) -> String {
    let mut json = StructuredDataWriter::new(false);
    write(&mut json, &LineIndex::new(source), None, diagnostic);
    json.end_object();
    json.finish()
}

/// The warnings, the first `before_analysis` of which the official compiler emits before it drops
/// `rootDir` from the filename.
fn reports(
    source: &str,
    filename: Filename<'_>,
    diagnostics: &[Diagnostic],
    before_analysis: usize,
) -> String {
    if diagnostics.is_empty() {
        return "[]".to_owned();
    }
    let lines = LineIndex::new(source);
    let adjusted = filename.reported(true);
    let unadjusted = filename.reported(false);
    let mut json = StructuredDataWriter::new(false);
    json.begin_array();
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        let named = if index < before_analysis {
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
