use super::*;

fn listed_of(lines: &[&str]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let sheet = crate::stylesheet::of(&component, &text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    listed(sheet, &text)
}

/// The official server's hovers on a style sheet with `@media`, nested rules, combinators,
/// pseudo-classes and pseudo-elements, attribute selectors, `:nth-child()` with `of`, empty blocks
/// right after a selector, a bare unknown at-rule, keyframes, a descriptor at-rule, an element name
/// after `&` and an at-rule a style rule's block does not read.
#[test]
fn matches_the_official_server() {
    let text = [
        "<div></div>",
        "<style>",
        "\t@media (min-width: 1px) /* c */ {",
        "\t\t.a > b:hover, &.c { color: red /* x */; --x: 1; Color: blue; }",
        "\t}",
        "\t.p { & .q, .r & { margin: 0 } .s ~ .t + u { padding: 0 } }",
        "\ta:not(#x, .y)::before:is(p) [data-x=\"a b\" i][lang|=en] ~ * { zoom: 1 }",
        "\tli:nth-child(2n+1 of .a .b), li:nth-child(odd of .a), li:nth-child(n of .a.b) {}",
        "\t.abc{}",
        "\t.x{}.y { margin-top: 1px }",
        "\t@view-transition;",
        "\t@keyframes spin { from { opacity: 0 } }",
        "\t:global(.g) :global { top: 0 }",
        "\t@font-face { font-family: x }",
        "\t.container { &span { i { color: red } } @keyframes k { to { top: 0 } } }",
        "</style>",
    ];
    let expected = [
        "3:2 3:2-3:14 marked 63c0a8cba3a3fe05",
        "3:7 3:2-3:14 marked 63c0a8cba3a3fe05",
        "3:8 3:2-3:14 marked 63c0a8cba3a3fe05",
        "3:14 3:2-3:14 marked 63c0a8cba3a3fe05",
        "3:16 3:16-3:19 marked 36361c2b4dac8b8b",
        "3:17 3:16-3:19 marked 36361c2b4dac8b8b",
        "3:19 3:16-3:19 marked 36361c2b4dac8b8b",
        "3:22 3:22-3:32 markdown 8e6072be2336815a",
        "3:27 3:22-3:32 markdown 8e6072be2336815a",
        "5:1 5:1-5:3 marked c3a0928519d05bb9",
        "5:3 5:1-5:3 marked c3a0928519d05bb9",
        "5:6 5:6-5:10 marked a95b06d7cc5d8559",
        "5:8 5:6-5:10 marked a95b06d7cc5d8559",
        "5:10 5:6-5:10 marked a95b06d7cc5d8559",
        "5:12 5:12-5:16 marked 224e58e07ff3887d",
        "5:15 5:12-5:16 marked 224e58e07ff3887d",
        "5:16 5:12-5:16 marked 224e58e07ff3887d",
        "5:19 5:19-5:28 markdown 32217843fc8d8176",
        "5:25 5:19-5:28 markdown 32217843fc8d8176",
        "5:31 5:31-5:42 marked df9d398a49b47b3a",
        "5:36 5:31-5:42 marked df9d398a49b47b3a",
        "5:41 5:31-5:42 marked df9d398a49b47b3a",
        "5:42 5:31-5:42 marked df9d398a49b47b3a",
        "5:45 5:45-5:55 markdown c5cde87b0f1ea3bd",
        "5:52 5:45-5:55 markdown c5cde87b0f1ea3bd",
        "6:1 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:2 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:14 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:22 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:29 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:45 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:58 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:59 6:1-6:59 marked 1920b0eb14f8b0b2",
        "6:62 6:62-6:69 markdown 2d3a496488abc1a5",
        "6:66 6:62-6:69 markdown 2d3a496488abc1a5",
        "7:1 7:1-7:28 marked 4af7bb00da930fad",
        "7:3 7:1-7:28 marked 4af7bb00da930fad",
        "7:28 7:1-7:28 marked 4af7bb00da930fad",
        "7:30 7:30-7:53 marked a562bcc5d3f62bcc",
        "7:32 7:30-7:53 marked a562bcc5d3f62bcc",
        "7:53 7:30-7:53 marked a562bcc5d3f62bcc",
        "7:55 7:55-7:78 marked 2c434537aa249879",
        "7:57 7:55-7:78 marked 2c434537aa249879",
        "7:78 7:55-7:78 marked 2c434537aa249879",
        "8:1 8:1-8:5 marked c7631bca9dcd67b4",
        "9:1 9:1-9:3 marked a23c6203bd3a4867",
        "9:3 9:1-9:3 marked a23c6203bd3a4867",
        "9:5 9:5-9:7 marked a7d87a8a22a8eb6a",
        "9:7 9:5-9:7 marked a7d87a8a22a8eb6a",
        "9:10 9:10-9:25 markdown a01e9ee13082d9b0",
        "9:20 9:10-9:25 markdown a01e9ee13082d9b0",
        "10:2 10:1-10:17 markdown cfb2174e81daa580",
        "11:26 11:26-11:36 markdown 6061fd0400350d9e",
        "11:33 11:26-11:36 markdown 6061fd0400350d9e",
        "12:1 12:1-12:20 marked 4a2546ff5e9cb862",
        "12:13 12:1-12:20 marked 4a2546ff5e9cb862",
        "12:20 12:1-12:20 marked 4a2546ff5e9cb862",
        "12:23 12:23-12:29 markdown 4887be07b242adaa",
        "12:26 12:23-12:29 markdown 4887be07b242adaa",
        "13:14 13:14-13:28 markdown 7c07cbf22aac3117",
        "13:25 13:14-13:28 markdown 7c07cbf22aac3117",
        "14:1 14:1-14:11 marked ba4729d635342b56",
        "14:11 14:1-14:11 marked ba4729d635342b56",
        "14:14 14:14-14:19 marked 64f33edda6ab00e2",
        "14:15 14:14-14:19 marked 64f33edda6ab00e2",
        "14:19 14:14-14:19 marked 64f33edda6ab00e2",
        "14:22 14:22-14:23 marked 91d553a4e4cc932b",
        "14:23 14:22-14:23 marked 91d553a4e4cc932b",
        "14:26 14:26-14:36 markdown 8e6072be2336815a",
        "14:31 14:26-14:36 markdown 8e6072be2336815a",
        "14:42 14:41-14:51 markdown d33049f7b1d54a0b",
    ];
    assert_eq!(
        listed_of(&text),
        expected.map(|line| format!("{line}\n")).concat()
    );
}
