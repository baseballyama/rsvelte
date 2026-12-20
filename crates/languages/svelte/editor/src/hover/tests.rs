use super::*;

fn listed_of(lines: &[&str]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    listed(&component, &text)
}

/// The official server's hovers on a component with an element, attributes, character references,
/// a component, a script and a style sheet: where each was asked, what it covers, its kind and its
/// contents' hash.
#[test]
fn matches_the_official_server() {
    let text = [
        "<script lang=\"ts\">",
        "\tlet x = 1;",
        "</script>",
        "",
        "<div class=\"a\" dir=\"rtl\" hidden onclick={() => x++}>",
        "\t&amp; &nbsp &zzz;",
        "\t<input type=\"text\" />",
        "\t<Foo bar=\"baz\" />",
        "</div>",
        "<style>",
        "\tdiv { color: red; }",
        "</style>",
    ];
    let expected = [
        "0:1 0:1-0:7 markdown a8665280a436c6a6",
        "0:8 0:8-0:12 markdown c3c057cf2310ba0b",
        "2:2 2:2-2:8 markdown a8665280a436c6a6",
        "4:1 4:1-4:4 markdown 4a87e9ccd6f2c172",
        "4:5 4:5-4:10 markdown 628a1473bdeda401",
        "4:15 4:15-4:18 markdown b5d106be5b086408",
        "4:25 4:25-4:31 markdown 646cdf4b1b6b72d6",
        "4:32 4:32-4:39 markdown b928462069533b30",
        "5:2 5:2-5:6 text 3240a2df50d3c277",
        "5:8 5:8-5:12 text 48b0055a3679f666",
        "6:2 6:2-6:7 markdown 01ba790ba8f17476",
        "8:2 8:2-8:5 markdown 4a87e9ccd6f2c172",
        "9:1 9:1-9:6 markdown d347c7749687dae8",
        "11:2 11:2-11:7 markdown d347c7749687dae8",
    ];
    let mut expected = expected.join("\n");
    expected.push('\n');
    assert_eq!(listed_of(&text), expected);
}
