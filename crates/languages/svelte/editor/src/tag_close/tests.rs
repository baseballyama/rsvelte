use super::*;

/// What svelte-language-server 0.18.6 writes after each `>` and `/`, from
/// `tools/oracle/tasks/svelte-tag-close.ts`.
#[test]
fn closes_as_the_language_server() {
    let text = include_str!("tests/sample.svelte");
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let expected = include_str!("tests/sample.txt");
    let actual = listed(&Markup::new(&component, text), text);
    for (expected, actual) in expected.lines().zip(actual.lines()) {
        assert_eq!(actual, expected);
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}
