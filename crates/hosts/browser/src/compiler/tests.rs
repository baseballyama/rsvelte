use super::*;

#[test]
fn a_component_compiles_to_the_strings_of_its_outcome() {
    let strings = compile(
        "<p>{a}</p><style>p { color: red }</style>",
        Some("App.svelte".to_owned()),
        None,
        Some("server".to_owned()),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(strings.len(), 6);
    assert!(strings[0].contains("$$renderer"), "{}", strings[0]);
    assert!(strings[4].starts_with("p.svelte-"), "{}", strings[4]);
}

#[test]
fn a_module_compiles_without_a_stylesheet() {
    let strings =
        compile_module("export const a = $state(1);", None, None, None, None, None).unwrap();
    assert_eq!(strings.len(), 4);
    assert!(strings[0].contains("export const a = 1;"), "{}", strings[0]);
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
