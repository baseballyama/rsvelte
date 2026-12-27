use std::path::Path;

use oxc_diagnostics::OxcDiagnostic;
use rsvelte_svelte_lint::project::register_without_files;

fn lint_document(path: &Path, text: &str, configuration: &str) -> Result<String, OxcDiagnostic> {
    let svelte = crate::lint::svelte(register_without_files);
    super::lint_document(path, text, configuration, Path::new("/"), svelte, None)
}

#[test]
fn reports_a_svelte_rule_and_an_oxlint_rule_in_a_component() {
    let configuration =
        r#"{ "rules": { "svelte/no-at-html-tags": "error", "no-debugger": "warn" } }"#;
    let text = "<script>\n\tdebugger;\n</script>\n\n{@html x}\n";
    let json = lint_document(Path::new("a.svelte"), text, configuration).unwrap();
    assert!(
        json.contains(r#""code": "svelte(no-at-html-tags)""#),
        "{json}"
    );
    assert!(json.contains(r#""code": "eslint(no-debugger)""#), "{json}");
}

#[test]
fn rejects_an_unknown_rule() {
    let error = lint_document(
        Path::new("a.ts"),
        "",
        r#"{ "rules": { "svelte/nope": "error" } }"#,
    )
    .unwrap_err();
    assert!(error.to_string().contains("'nope' not found"), "{error}");
}

#[test]
fn refuses_a_javascript_plugin_without_a_host_that_runs_it() {
    let configuration = r#"{ "jsPlugins": ["./missing.js"] }"#;
    let error = lint_document(Path::new("a.ts"), "", configuration).unwrap_err();
    assert!(error.to_string().contains("./missing.js"), "{error}");
}
