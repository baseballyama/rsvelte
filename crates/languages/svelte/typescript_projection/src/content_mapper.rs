use rsvelte_kernel::output::emitter::Emitter;
use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::parse::parse_for_editor_as_checked;
use rsvelte_svelte_syntax::syntax_tree::Component;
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
        Err(error) => project_for_editor(path, source)
            .map(|projected| (projected, Some(error)))
            .ok_or_else(|| (1, error.message.clone(), error.span, Unprojected::Thrown)),
        Ok(component) => project(component, path, source)
            .map(|projected| (projected, None))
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
        Ok(((extension, mut projection), error)) => {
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
            if let Some(error) = error {
                write_diagnostic(1, &error.message, error.span, output);
            }
        }
        Err((code, message, span, why)) => {
            let mut text = crate::unprojected(source, why);
            if untyped && matches!(why, Unprojected::Unsupported(_)) {
                text.push_str(UNTYPED_STAND_IN);
            }
            output
                .write_string(".ts")
                .key("text")
                .write_string(&format!("{header}{text}"));
            write_diagnostic(code, &message, span, output);
        }
    }
    output.end_object();
}

/// The extension and the text of the projection of `component`.
fn project(
    component: &Component,
    path: &str,
    source: &str,
) -> Result<(&'static str, Emitter), crate::Refusal> {
    let tree = crate::lower::lower_for_editor(component, source, path)?;
    Ok((
        tree.extension(),
        crate::emit::emit_for_editor(&tree, source, path),
    ))
}

/// The projection of a component whose markup does not parse, as while a person types in it, so
/// that the checker still completes there.
fn project_for_editor(path: &str, source: &str) -> Option<(&'static str, Emitter)> {
    let component = parse_for_editor_as_checked(source).ok()?;
    project(&component, path, source).ok()
}

/// The one error of the component.
fn write_diagnostic(code: u32, message: &str, span: Span, output: &mut StructuredDataWriter) {
    output
        .key("diagnostics")
        .begin_array()
        .begin_object()
        .key("code")
        .write_number(code)
        .key("messageText")
        .write_string(message)
        .key("start")
        .write_number(span.start_offset)
        .key("length")
        .write_number(span.len())
        .end_object()
        .end_array();
}

#[cfg(test)]
mod tests;
