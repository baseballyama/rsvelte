use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_content_mapper::write_mappings_after;

use crate::Unprojected;

/// Hides the global `__rsvelte_javascript_export` in one JavaScript component.
const UNTYPED: &str = "\n/** @template T @typedef {any} __rsvelte_javascript_export */\n";

/// [`UNTYPED`] in a stand-in, which is TypeScript.
const UNTYPED_STAND_IN: &str = "type __rsvelte_javascript_export<T> = any;\n";

/// The projection of the component at `path` after the lines of `header`, as the check prints it.
/// The default export of a JavaScript component is `any` where an import of it is `untyped`.
pub fn write_transform(
    path: &str,
    source: &str,
    untyped: bool,
    header: &str,
    output: &mut StructuredDataWriter,
) {
    let component = crate::read_alone(source);
    let result = match &component {
        Err(error) => Err((1, error.message.clone(), error.span, Unprojected::Thrown)),
        Ok(component) => crate::lower_alone(component, source, path)
            .map(|tree| {
                (
                    tree.extension(),
                    crate::emit::emit_for_editor(&tree, source, path),
                )
            })
            .map_err(|error| match error {
                crate::Refusal::Unsupported(unsupported) => (
                    2,
                    format!("unsupported projection: {}", unsupported.what),
                    unsupported.span(),
                    Unprojected::Unsupported(component),
                ),
                crate::Refusal::Thrown { message, span } => {
                    (2, message.to_owned(), span, Unprojected::Thrown)
                }
            }),
    };
    output.begin_object().key("extension");
    match result {
        Ok((extension, mut projection)) => {
            if untyped {
                projection.out.push_str(UNTYPED);
            }
            output.write_string(extension);
            output
                .key("text")
                .write_string(&format!("{header}{}", projection.out));
            write_mappings_after(
                header.len() as u32,
                &projection.mappings,
                &projection.atoms,
                output,
            );
        }
        Err((code, message, span, why)) => {
            let mut text = crate::unprojected(source, why);
            if untyped && matches!(why, Unprojected::Unsupported(_)) {
                text.push_str(UNTYPED_STAND_IN);
            }
            output
                .write_string(".ts")
                .key("text")
                .write_string(&format!("{header}{text}"))
                .key("diagnostics")
                .begin_array();
            write_diagnostic(code, &message, span, output);
            output.end_array();
        }
    }
    output.end_object();
}

fn write_diagnostic(code: u32, message: &str, span: Span, output: &mut StructuredDataWriter) {
    output
        .begin_object()
        .key("code")
        .write_number(code)
        .key("messageText")
        .write_string(message)
        .key("start")
        .write_number(span.start_offset)
        .key("length")
        .write_number(span.len())
        .end_object();
}
