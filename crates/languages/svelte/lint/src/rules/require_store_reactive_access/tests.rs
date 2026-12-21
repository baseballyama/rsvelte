use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Severity;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::LineBreaks;

/// The 1-based lines `svelte/require-store-reactive-access` reports.
fn reported_lines(source_text: &str) -> Vec<u32> {
    let mut registry = Registry::new();
    crate::register(&mut registry);
    let document =
        Document::new("test.svelte".to_owned(), source_text.to_owned()).expect("valid source");
    let context = DocumentContext::new(&document, registry.artifacts());
    let mut configuration = crate::Configuration::new(crate::LintSettings::default());
    configuration
        .rule(
            "svelte/require-store-reactive-access",
            Severity::Error,
            &[],
            &[],
        )
        .expect("a known rule");
    let lines = context.lines(LineBreaks::Ecmascript);
    crate::lint(&context, &configuration)
        .expect("source parses")
        .into_iter()
        .map(|f| lines.line(f.diagnostic.span.start_offset))
        .collect()
}

#[test]
fn an_object_method_s_computed_key_is_checked() {
    // ESTree reads an object method as a `Property`, which the rule checks.
    let source_text = "<script>\n  import { writable } from 'svelte/store';\n  const store = \
        writable(1);\n  $: o = {\n    [store]() {},\n    get [store]() { return 1; },\n  };\n\
        </script>\n";
    assert_eq!(reported_lines(source_text), [5, 6]);
}
