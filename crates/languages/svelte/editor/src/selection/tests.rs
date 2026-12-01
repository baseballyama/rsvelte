use super::*;

/// What svelte-language-server 0.18.6 gives at each place, from
/// `tools/oracle/tasks/svelte-selection.ts`.
#[test]
fn grows_as_the_language_server() {
    let text = include_str!("tests/markup.svelte");
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let expected = include_str!("tests/markup.txt");
    let actual = listed(&component, text);
    for (expected, actual) in expected.lines().zip(actual.lines()) {
        assert_eq!(actual, expected);
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}

/// A script's and the style sheet's text are other parts' to answer.
#[test]
fn answers_nothing_in_a_script() {
    let text = "<script>\n\tlet a = 1;\n</script>\n<p>{a}</p>\n";
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    assert_eq!(ranges(&component, text, 10), None);
    assert_eq!(
        ranges(&component, text, 35),
        Some(vec![
            Span::new(35, 36),
            Span::new(34, 37),
            Span::new(31, 41)
        ])
    );
}
