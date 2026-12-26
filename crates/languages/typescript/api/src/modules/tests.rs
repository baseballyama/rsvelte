use std::path::PathBuf;

use super::{SymbolResponse, VALUE_MODULE};

#[test]
fn a_module_is_named_by_its_file_or_else_its_ambient_pattern() {
    let module = |name: &str, declaration: &str| {
        let symbol = serde_json::json!({
            "name": format!("\"{name}\""),
            "flags": VALUE_MODULE,
            "valueDeclaration": declaration,
        });
        let symbol: SymbolResponse = serde_json::from_value(symbol).unwrap();
        symbol.module()
    };
    // (name, declaration, module); the checker lowers the case of a path where the disk ignores it.
    let cases = [
        (
            "/P/Icon.svelte",
            "1.307.#7./p/icon.svelte",
            "/P/Icon.svelte",
        ),
        (
            "/P/Icon.svelte",
            "1.307.#7./p/icon.svelte.d.ts",
            "/P/Icon.svelte.d.ts",
        ),
        ("/P/m.svelte", "1.307.#7./P/m.svelte.ts", "/P/m.svelte.ts"),
        ("/P/index", "1.307.#7./P/index.js", "/P/index.js"),
        ("*.svelte", "4.267.#7./P/ambient.d.ts", "*.svelte"),
    ];
    for (name, declaration, expected) in cases {
        assert_eq!(
            module(name, declaration),
            Some(PathBuf::from(expected)),
            "{declaration}"
        );
    }
}
