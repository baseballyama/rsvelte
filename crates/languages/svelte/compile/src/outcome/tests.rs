use crate::{CompileOptions, outcome};

fn strings(source: &str) -> Vec<String> {
    outcome(source, &CompileOptions::default(), None)
}

#[test]
fn a_component_without_a_stylesheet_is_four_strings() {
    let [code, map, warnings, sets] = <[String; 4]>::try_from(strings("<p>a</p>")).unwrap();
    assert!(code.contains("<p>a</p>"), "{code}");
    assert!(map.starts_with('{'), "{map}");
    assert_eq!(warnings, "[]");
    assert_eq!(sets, "");
}

#[test]
fn the_options_a_component_sets_follow_the_warnings() {
    let source = "<svelte:options css=\"injected\" runes /><p>a</p>";
    let [_, _, _, sets] = <[String; 4]>::try_from(strings(source)).unwrap();
    assert_eq!(sets, "css runes");
}

#[test]
fn a_stylesheet_and_every_warning_follow_the_code() {
    let source = "<img src=\"a.png\"><img src=\"b.png\"><style>img { color: red }</style>";
    let [_, _, warnings, _, code, map] = <[String; 6]>::try_from(strings(source)).unwrap();
    assert_eq!(
        warnings
            .matches(r#""code":"a11y_missing_attribute""#)
            .count(),
        2
    );
    assert!(
        warnings.starts_with("[{") && warnings.ends_with("}]"),
        "{warnings}"
    );
    assert!(code.starts_with("img.svelte-"), "{code}");
    assert!(map.starts_with('{'), "{map}");
}

#[test]
fn an_error_is_its_report_alone_with_the_lines_columns_and_characters_of_its_ends() {
    let [report] = <[String; 1]>::try_from(strings("é\n<p>{</p>")).unwrap();
    assert!(
        report.starts_with(r#"{"code":"js_parse_error","#),
        "{report}"
    );
    assert!(
        report.contains(r#""start":{"line":2,"column":4,"character":6}"#),
        "{report}"
    );
}
