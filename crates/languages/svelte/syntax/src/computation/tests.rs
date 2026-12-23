use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::source::document::Document;

use super::{fully_parsed, parsed_for_editor, parsed_reading_scripts_as_typescript, register};

#[test]
fn only_an_editor_reads_the_tree_a_parse_error_left_whole() {
    let mut registry = Registry::new();
    register(&mut registry);
    // Whole after the error, then stopped by a later one.
    for (source, editor_reads) in [
        ("<svelte:element />\n<p>a</p>\n", true),
        ("<svelte:element />{", false),
    ] {
        let document = Document::new("A.svelte".to_owned(), source.to_owned()).expect("small");
        let context = DocumentContext::new(&document, registry.artifacts());
        assert_eq!(
            fully_parsed(&context).expect_err(source).code,
            "svelte_element_missing_this"
        );
        assert!(
            parsed_reading_scripts_as_typescript(&context).is_err(),
            "{source}"
        );
        assert_eq!(
            parsed_for_editor(&context).is_ok(),
            editor_reads,
            "{source}"
        );
    }
}
