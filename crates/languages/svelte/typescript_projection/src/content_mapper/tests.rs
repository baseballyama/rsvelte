use rsvelte_kernel::output::structured_data::StructuredDataWriter;

use super::write_transform;

#[test]
fn a_style_sheet_error_does_not_stop_the_content_mapper() {
    let mut output = StructuredDataWriter::new(false);
    write_transform(
        "/p/App.svelte",
        "<script>let a = 1;</script><style>a { b: c; </style>",
        false,
        "",
        &mut output,
    );
    let output = output.finish();
    assert!(!output.contains("\"diagnostics\""), "{output}");
    assert!(output.contains("let a = 1;"), "{output}");
}

#[test]
fn markup_that_does_not_parse_projects_beside_its_error() {
    for (markup, projected) in [
        ("<p>{item.}</p>", "item."),
        ("{#each  as x}{x}{/each}", "__rsvelte_each()"),
        ("<X bind:value={} />", "\\\"value\\\": ,"),
        ("<item.", "__rsvelte_component(item.)"),
    ] {
        let mut output = StructuredDataWriter::new(false);
        let source = format!("<script>let item = 1;</script>{markup}");
        write_transform("/p/App.svelte", &source, false, "", &mut output);
        let output = output.finish();
        assert!(output.contains("\"diagnostics\""), "{markup}: {output}");
        assert!(output.contains(projected), "{markup}: {output}");
    }
}
