use super::*;

#[test]
fn a_component_compiles_to_the_outcome_of_the_addon() {
    let json = compile(
        "<p>{a}</p><style>p { color: red }</style>",
        Some("App.svelte".to_owned()),
        Some("server".to_owned()),
        None,
        None,
        None,
        None,
    )
    .unwrap();
    assert!(json.starts_with(r#"{"compiled":{"js":{"code":"#), "{json}");
    assert!(json.contains(r#""css":{"code":"p.svelte-"#), "{json}");
    assert!(json.ends_with(r#""warnings":[]}}"#), "{json}");
}

#[test]
fn an_error_has_the_lines_columns_and_characters_of_its_ends() {
    let json = compile("é\n<p>{</p>", None, None, None, None, None, None).unwrap();
    assert!(
        json.starts_with(r#"{"error":{"code":"js_parse_error","#),
        "{json}"
    );
    assert!(
        json.contains(r#""start":{"line":2,"column":4,"character":6}"#),
        "{json}"
    );
}

#[test]
fn a_module_compiles_without_a_stylesheet() {
    let json = compile_module("export const a = $state(1);", None, None, None).unwrap();
    assert!(json.contains(r#""css":null"#), "{json}");
    assert!(json.contains("export const a = 1;"), "{json}");
}

#[test]
fn a_component_parses_to_its_syntax_tree_or_its_report() {
    let parsed = parse(b"<p>{a}</p>", false, 0, 0).expect("UTF-8");
    assert!(parsed.kinds.unwrap().contains(r#""RegularElement""#));
    assert!(parsed.keys.unwrap().contains(r#""fragment""#));
    assert!(parsed.tokens.is_some());
    let failed = parse(b"<p>{</p>", false, 0, 0).expect("UTF-8");
    assert!(failed.tokens.is_none());
    assert!(
        failed
            .error
            .unwrap()
            .starts_with(r#"{"code":"js_parse_error""#)
    );
}
