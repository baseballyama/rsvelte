//! Serves the projections a check stored, and projects any other document, such as a component
//! the checker found in a package, when the checker asks for it, by its language.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    rsvelte_typescript_content_mapper::serve_precomputed_or(|input, output| {
        // The checker sends a file of the extensions the check maps, which are spelled exactly.
        if std::path::Path::new(input.file_name).extension() == Some("vue".as_ref()) {
            rsvelte_vue_check::content_mapper::write_transform(
                input.content,
                input.untyped,
                output,
            );
        } else {
            rsvelte_svelte_typescript_projection::content_mapper::write_transform(
                input.file_name,
                input.content,
                input.untyped,
                input.header,
                output,
            );
        }
        Ok(())
    })
}
