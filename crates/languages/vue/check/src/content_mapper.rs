//! What the content mapper serves for a component no store holds, such as one the checker found
//! in a package.

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_typescript_content_mapper::write_mappings;
use rsvelte_vue_semantic::compiler_syntax_tree::lower;
use rsvelte_vue_semantic::resolve::resolve;
use rsvelte_vue_syntax::parse::parse;

use crate::registration::STAND_IN;

/// A JavaScript component the projection does not cover, as TypeScript reads a JavaScript file
/// it does not check.
const UNTYPED: &str = "export default /** @type {any} */ (0);\n";

/// Whether vue-tsc reads a component with this text as JavaScript: its `<script setup>` is not
/// TypeScript. A component that does not parse reads as TypeScript.
#[must_use]
pub fn reads_as_javascript(text: &str) -> bool {
    parse(text).is_ok_and(|component| component.script.is_some() && !component.typescript)
}

/// The modules the scripts of a component with this text name.
pub(crate) fn imports(text: &str) -> Vec<rsvelte_typescript_check::Import> {
    parse(text).map_or_else(
        |_| Vec::new(),
        |component| {
            let program = component.javascript.get_program(component.program);
            rsvelte_typescript_check::imports(program, text)
        },
    )
}

/// The names a component with this text exports but the default.
pub(crate) fn exports(text: &str) -> Vec<String> {
    parse(text).map_or_else(
        |_| Vec::new(),
        |component| {
            rsvelte_typescript_check::exports(component.javascript.get_program(component.program))
        },
    )
}

/// The projection of the component `source`, as the check stores one, or an `any` export where an
/// import of it is `untyped`.
pub fn write_transform(source: &str, untyped: bool, output: &mut StructuredDataWriter) {
    if untyped {
        output.begin_object().key("extension").write_string(".js");
        output.key("text").write_string(UNTYPED).end_object();
        return;
    }
    let component = match parse(source) {
        Ok(component) => component,
        Err(error) => {
            let span = error.span;
            return write_refused(&error.message, (span.start_offset, span.len()), output);
        }
    };
    let lowered = lower(&component, source);
    let resolution = resolve(
        &component.javascript,
        component.program,
        None,
        lowered.as_ref(),
    );
    output.begin_object().key("extension");
    match crate::project::project(&component, source, &resolution) {
        Ok(projection) => {
            let projection_extension = if projection.javascript { ".js" } else { ".ts" };
            let emitter = projection.emitter;
            output
                .write_string(projection_extension)
                .key("text")
                .write_string(&emitter.out);
            write_mappings(&emitter.mappings, &emitter.atoms, output);
            output.end_object();
        }
        Err(_) if component.script.is_some() && !component.typescript => {
            output.write_string(".js").key("text").write_string(UNTYPED);
            output.end_object();
        }
        Err(unsupported) => {
            let span = unsupported.span();
            output
                .write_string(".ts")
                .key("text")
                .write_string(STAND_IN);
            write_diagnostic(
                &format!("unsupported projection: {}", unsupported.what),
                (span.start_offset, span.len()),
                output,
            );
        }
    }
}

/// A component that does not parse reads as [`STAND_IN`], with the parse error.
fn write_refused(message: &str, (start, length): (u32, u32), output: &mut StructuredDataWriter) {
    output
        .begin_object()
        .key("extension")
        .write_string(".ts")
        .key("text")
        .write_string(STAND_IN);
    write_diagnostic(message, (start, length), output);
}

/// Ends the object with `message` as its one diagnostic.
fn write_diagnostic(message: &str, (start, length): (u32, u32), output: &mut StructuredDataWriter) {
    output
        .key("diagnostics")
        .begin_array()
        .begin_object()
        .key("code")
        .write_number(1)
        .key("messageText")
        .write_string(message)
        .key("start")
        .write_number(start)
        .key("length")
        .write_number(length)
        .end_object()
        .end_array()
        .end_object();
}
