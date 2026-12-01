use super::*;

/// What `vscode-css-languageservice` 6.3.10 gives at each place.
#[test]
fn grows_as_the_language_service() {
    let text = concat!(
        "<div class=\"a\"></div>\n<style>\n\t.a { color: red; --x: 1px; }\n\t/* c */\n",
        "\t@media (min-width: 1px) { .a > p:hover { margin: 0 auto } }\n</style>\n",
    );
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let sheet = crate::stylesheet::of(&component, text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    // The official ranges, from `tools/oracle/tasks/svelte-css-selection.ts`.
    let expected = include_str!("grows.txt");
    assert_eq!(listed(sheet, text), expected);
}

/// Outside every node the range is where the cursor is.
#[test]
fn is_the_cursor_outside_every_node() {
    let text = "<style>\n\t.a {}\n</style>";
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let sheet = crate::stylesheet::of(&component, text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    assert_eq!(ranges(sheet, text, 8), Some(vec![Span::new(8, 8)]));
    assert_eq!(ranges(sheet, text, 2), None);
}

/// The sheet runs from its first token to its last, so an HTML comment's `<!--` starts it and a
/// comment ends nothing.
#[test]
fn spans_the_sheet_from_its_first_token_to_its_last() {
    let text = "<style>\n\t/* a */ <!-- --> .a { b: c }\n\t/* c */\n</style>\n";
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let sheet = crate::stylesheet::of(&component, text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    // The official ranges, from `tools/oracle/tasks/svelte-css-selection.ts`.
    assert_eq!(listed(sheet, text), include_str!("tokens.txt"));
}
