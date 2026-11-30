use super::*;

fn listed_of(lines: &[&str]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    listed(&component, &text)
}

/// The official server's completions on a component with a script, attributes, data attributes,
/// character references, a component, an element its parent's end tag closes and a style sheet:
/// where each was asked, how many items there are and their hash.
#[test]
fn matches_the_official_server() {
    let text = [
        "<script lang=\"ts\">",
        "\tlet x = 1;",
        "</script>",
        "",
        "<div class=\"a\" dir=\"rtl\" data-id=\"1\" onclick={() => x++}>",
        "\t&amp; &nbsp &zzz;",
        "\t<input type=\"text\" />",
        "\t<Foo bar=\"baz\" />",
        "\t<p>",
        "\t\t<span title=\"a &lt; b\" data-id data-k=\"2\">x</span>",
        "</div>",
        "<style>",
        "\tdiv { color: red; }",
        "</style>",
    ];
    let expected = [
        "0:1 132 0 5d736634c4cbd6eb",
        "0:8 261 0 0169e741824db843",
        "0:14 0 0 e3b0c44298fc1c14",
        "2:2 127 0 74e7c4816e86ba72",
        "4:1 131 0 07e8793218da97e9",
        "4:5 247 0 ba16f4c3ada79b14",
        "4:12 0 0 e3b0c44298fc1c14",
        "4:15 247 0 15f0efcc4abfebd5",
        "4:20 3 0 5e5ac95ffa0c1c95",
        "4:25 247 0 ab77f5a8d53fcbf2",
        "4:34 0 0 e3b0c44298fc1c14",
        "4:37 247 0 25c223cbe4df6649",
        "5:2 2125 0 b98e039457d18336",
        "5:8 2125 0 13d6c49821ec28b0",
        "5:14 2125 0 07e730283214f53c",
        "6:2 132 0 e4f840f0b848255b",
        "6:8 288 0 a7dd884c270d0694",
        "6:14 23 0 d05821f96dd3c40e",
        "7:2 0 0 e3b0c44298fc1c14",
        "7:6 0 0 e3b0c44298fc1c14",
        "7:11 0 0 e3b0c44298fc1c14",
        "8:2 132 0 4104acd4ba637118",
        "9:3 132 0 82cfb0f1f66b2e2d",
        "9:8 248 0 686a8fbc24cbfed7",
        "9:15 0 0 e3b0c44298fc1c14",
        "9:18 2125 0 01039893ce62cbc0",
        "9:25 248 0 825b88c72cc624d7",
        "9:33 248 0 2045b347fdc87d2d",
        "9:41 0 0 e3b0c44298fc1c14",
        "9:47 1 0 861ebd5197c4a680",
        "10:2 1 0 04b4eec07e697248",
        "11:1 131 0 03575076e202b92a",
        "13:2 127 0 48e505e432aa9300",
    ];
    let mut expected = expected.join("\n");
    expected.push('\n');
    assert_eq!(listed_of(&text), expected);
}

/// The official server's completions while a component is typed, where only the loose parser
/// reads it: how many items there are and their hash.
#[test]
fn matches_the_official_server_while_a_component_is_typed() {
    let cases = [
        ("<div>\n\t<d\n</div>\n", 9, "131 0 c012d13c6a41f21b"),
        ("<div class=\"a\" \n", 15, "248 0 010dee798dcbad20"),
        ("<div cl\n", 7, "249 0 e2dab0d642de72fa"),
        ("<p>a &am\n", 8, "2125 0 b9e0dd2358560416"),
        (
            "<ul>\n\t<li class=\"x\" \n</ul>\n",
            20,
            "250 0 ffdf520fe9584507",
        ),
        ("<div>\n\t<\n</div>\n", 8, "132 0 1e4b5533b2e1dee9"),
        ("<div>\n\t</\n", 9, "1 0 773b51e7a591a225"),
        ("<div>\n\t<p>a</\n</div>\n", 13, "1 0 973ee401b0aa2f6b"),
        ("<\n", 1, "132 0 260ea5d1d32b1a66"),
        ("<div>\n</di\n", 10, "1 0 8128577948523b22"),
        ("<ul>\n\t<li>\n\t<\n</ul>\n", 13, "132 0 3cd35af1516dcd71"),
    ];
    for (text, offset, expected) in cases {
        let component =
            rsvelte_svelte_syntax::parse::parse_for_editor(text).expect("parses loosely");
        let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
        let items = completions(&Markup::new(&component, text), text, offset, true);
        assert_eq!(described(&lines, &items), expected, "{text:?}");
    }
}
