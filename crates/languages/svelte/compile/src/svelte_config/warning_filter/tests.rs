use crate::svelte_config::{Warning, parse};

/// Which of `codes` the `warningFilter` of `config` keeps, or `None` without a filter read.
fn kept(config: &str, codes: &[&str]) -> Option<Vec<String>> {
    let handler = parse(config)
        .expect("the configuration parses")
        .on_warning?;
    Some(
        (codes.iter())
            .filter_map(|code| {
                (handler.0)(Warning {
                    code: (*code).to_owned(),
                    message: format!("about {code}"),
                })
            })
            .map(|warning| warning.code)
            .collect(),
    )
}

const CODES: &[&str] = &[
    "a11y_missing_attribute",
    "css_unused_selector",
    "state_referenced_locally",
];

fn keeps(filter: &str) -> Option<Vec<String>> {
    kept(
        &format!("export default {{ compilerOptions: {{ warningFilter: {filter} }} }};"),
        CODES,
    )
}

fn codes(codes: &[&str]) -> Vec<String> {
    codes.iter().map(|code| (*code).to_owned()).collect()
}

#[test]
fn a_filter_of_codes_and_messages_is_read() {
    assert_eq!(
        keeps("(warning) => !warning.code.startsWith('a11y')"),
        Some(codes(&["css_unused_selector", "state_referenced_locally"]))
    );
    assert_eq!(
        keeps("(w) => w.code !== 'css_unused_selector' && !w.message.includes('state')"),
        Some(codes(&["a11y_missing_attribute"]))
    );
    assert_eq!(
        keeps("({ code }) => { return ['css_unused_selector'].includes(code); }"),
        Some(codes(&["css_unused_selector"]))
    );
    assert_eq!(
        keeps("function (w) { return w.code.endsWith('locally') || false; }"),
        Some(codes(&["state_referenced_locally"]))
    );
}

#[test]
fn a_filter_through_constants_is_read() {
    let config = "const ignored = ['a11y_missing_attribute', 'css_unused_selector'];\n\
                  const filter = (w) => !ignored.includes(w.code);\n\
                  export default { compilerOptions: { warningFilter: filter } };";
    assert_eq!(
        kept(config, CODES),
        Some(codes(&["state_referenced_locally"]))
    );
}

#[test]
fn a_filter_with_other_code_filters_nothing() {
    for filter in [
        "(w) => shouldKeep(w)",
        "(w) => w.code.toUpperCase() !== 'X'",
        "(w) => { console.log(w); return true; }",
        "(w) => w.filename !== 'x'",
        "(w) => w.code ?? true",
    ] {
        assert!(keeps(filter).is_none(), "{filter}");
    }
}
