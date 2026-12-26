//! An `export { name }` that nothing in the module declares, which acorn rejects as it parses.

use super::*;

/// The codes and first message lines of `source` compiled as `filename`, on the client.
fn errors(filename: &str, source: &str) -> Vec<(String, String)> {
    let output = output(filename, source, Target::Client);
    (output.diagnostics.iter())
        .map(|d| {
            let message = d.message.lines().next().unwrap_or_default();
            (d.code.to_string(), message.to_owned())
        })
        .collect()
}

#[test]
fn a_module_rejects_an_export_nothing_declares_as_acorn_does() {
    // svelte 5.62.0's `compileModule`, after TypeScript 6.0.3's emit for a `.svelte.ts` module.
    for (filename, source, name) in [
        ("a.svelte.js", "export { A };", "A"),
        ("a.svelte.js", "export { A as default };", "A"),
        // Acorn raises it before the analysis, which would reject the reassigned state.
        (
            "a.svelte.js",
            "export { A, B };\nlet x = $state(1); x = 2; export { x };",
            "A",
        ),
        ("a.svelte.ts", "type A = 1; export { A };", "A"),
        ("a.svelte.ts", "export { A } from './x'; export { B };", "B"),
        // TypeScript's emit drops the import, so nothing binds the name.
        ("a.svelte.ts", "import A = require('x'); export { A };", "A"),
        (
            "a.svelte.ts",
            "export import A = require('x'); export { A };",
            "A",
        ),
        (
            "a.svelte.ts",
            "import type A = require('x'); export { A };",
            "A",
        ),
    ] {
        let message = format!("Export '{name}' is not defined");
        let want = vec![("js_parse_error".to_owned(), message)];
        assert_eq!(errors(filename, source), want, "{source:?}");
    }
}
