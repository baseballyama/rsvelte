use rsvelte_svelte_format::options::{Part, SortOrder, TrailingComma};

use super::*;

fn config(json: &str) -> FormatConfig {
    serde_json::from_str(json).unwrap()
}

#[test]
fn the_svelte_options_are_oxfmts_with_prettiers_defaults() {
    let options = svelte(&config(
        r#"{
            "useTabs": true,
            "trailingComma": "es5",
            "htmlWhitespaceSensitivity": "ignore",
            "svelte": {
                "indentScriptAndStyle": false,
                "sortOrder": "markup-styles-scripts-options"
            }
        }"#,
    ))
    .unwrap();
    assert!(options.use_tabs);
    assert_eq!(options.trailing_comma, TrailingComma::Es5);
    assert_eq!(
        options.markup_whitespace_sensitivity,
        WhitespaceSensitivity::Ignore
    );
    assert!(!options.svelte_indent_script_and_style);
    assert_eq!(
        options.svelte_sort_order,
        SortOrder(Some([
            Part::Markup,
            Part::Styles,
            Part::Scripts,
            Part::Options
        ]))
    );
    let unset = svelte(&config(r#"{ "svelte": true }"#)).unwrap();
    assert_eq!(unset, Options::default());
}

#[test]
fn a_sort_order_that_is_not_one_is_an_error() {
    let error = svelte(&config(r#"{ "svelte": { "sortOrder": "scripts" } }"#)).unwrap_err();
    assert!(
        error.contains("`scripts` is not a svelteSortOrder"),
        "{error}"
    );
}
