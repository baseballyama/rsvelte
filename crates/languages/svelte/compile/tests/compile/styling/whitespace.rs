//! The whitespace of a style sheet, against svelte 5.62.0's `compile` (`whitespace.json`).

use rsvelte_svelte_compile::{OutputIdentity, stylesheet};

/// Svelte reads JavaScript's `\s` between the parts of a sheet, which holds U+2028, U+00A0,
/// U+FEFF and the other Unicode spaces, and not U+0085.
#[test]
fn a_sheet_reads_whitespace_as_javascript_does() {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("whitespace.json")).expect("cases");
    let mut failures = Vec::new();
    for case in &cases {
        let source = format!(
            "{}<style>{}</style>",
            case["markup"].as_str().expect("markup"),
            case["style"].as_str().expect("style")
        );
        let sheet_error = match rsvelte_svelte_syntax::parse::parse(&source) {
            Err(error) => Some(rsvelte_kernel::diagnostics::Diagnostic::from(error)),
            Ok(component) => component
                .style
                .as_ref()
                .and_then(|style| style.sheet.as_ref().err().cloned()),
        };
        let actual = match sheet_error {
            Some(error) => serde_json::json!({
                "error": error.code.to_string(),
                "span": [error.span.start_offset, error.span.end_offset],
            }),
            None => {
                serde_json::json!({ "css": super::super::analyzed(&source, "App.svelte", |input, _, analysis| {
                stylesheet::scoped_stylesheet(
                    &input.component,
                    analysis,
                    &OutputIdentity {
                        name: "App".into(),
                        head_hash: None,
                        stylesheet_hash: Some("svelte-h".into()),
                    },
                )
            })
            .expect("parses") })
            }
        };
        let mut expected = case.clone();
        expected
            .as_object_mut()
            .expect("a case is an object")
            .retain(|key, _| key != "markup" && key != "style");
        if actual != expected {
            failures.push(format!(
                "{source:?}\n  expected {expected}\n  actual   {actual}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}
