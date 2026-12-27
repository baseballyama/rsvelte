//! The names a component's script declares, in its outline and among the workspace's symbols.

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::typecheck::typecheck_config;

const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"target":"esnext","strict":true,"skipLibCheck":true,"noEmit":true,"types":[]},
"files":["src/App.svelte","src/math.ts"]}"#;

const APP: &str = "<script module lang=\"ts\">\n\
                   \texport const size = 3;\n\
                   </script>\n\
                   \n\
                   <script lang=\"ts\">\n\
                   \tlet { label }: { label: string } = $props();\n\
                   \tfunction pick(n: number) {\n\
                   \t\tconst inner = n;\n\
                   \t\treturn inner;\n\
                   \t}\n\
                   </script>\n\
                   \n\
                   <p>{label}{pick(size)}</p>\n\
                   \n\
                   <style>\n\
                   \tp { color: red }\n\
                   </style>\n";

const MATH: &str = "export function pickOther() {}\n";

fn project() -> Scratch {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    Scratch::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", TSCONFIG),
        ("node_modules/.keep", ""),
        ("src/App.svelte", APP),
        ("src/math.ts", MATH),
    ])
}

/// The names of `symbols`, each with those in it.
fn names(symbols: &Value) -> Value {
    (symbols.as_array().into_iter().flatten())
        .map(|symbol| match names(&symbol["children"]) {
            Value::Array(children) if children.is_empty() => symbol["name"].clone(),
            children => json!([symbol["name"], children]),
        })
        .collect()
}

#[test]
fn the_outline_nests_the_names_of_the_scripts_in_their_elements() {
    let root = project();
    let nested = json!({ "textDocument": { "documentSymbol": {
        "hierarchicalDocumentSymbolSupport": true } } });
    let mut client = Client::capable(&root, nested);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let outline = client.request(
        "textDocument/documentSymbol",
        &json!({ "textDocument": { "uri": uri(&app) } }),
    );
    assert_eq!(
        names(&outline),
        json!([
            ["script", ["size"]],
            ["script", ["label", ["pick", ["inner"]]]],
            "p",
            ["style", ["p"]],
        ]),
        "{outline}"
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn an_editor_without_nested_symbols_gets_them_in_one_list() {
    let root = project();
    let (mut client, _) = Client::start(&root, false);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let listed = client.request(
        "textDocument/documentSymbol",
        &json!({ "textDocument": { "uri": uri(&app) } }),
    );
    let of_scripts: Vec<(&Value, &Value)> = (listed.as_array().into_iter().flatten())
        .filter(|symbol| symbol["kind"] != 8 && symbol["kind"] != 5)
        .map(|symbol| (&symbol["name"], &symbol["containerName"]))
        .collect();
    assert_eq!(
        of_scripts,
        [
            (&json!("size"), &Value::Null),
            (&json!("label"), &json!("script")),
            (&json!("pick"), &json!("script")),
            (&json!("inner"), &json!("pick")),
        ],
        "{listed}"
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_workspaces_symbols_are_those_the_files_declare() {
    let root = project();
    // An editor's own TypeScript finds those of the scripts, unless rsvelte serves them.
    for (arguments, expected) in [
        (&[][..], &["pick"][..]),
        (&["--typescript-files"][..], &["pick", "pickOther"][..]),
    ] {
        let (mut client, initialized) = Client::start_with(&root, false, arguments);
        assert_ne!(
            initialized["capabilities"]["workspaceSymbolProvider"],
            Value::Null
        );
        // The checker reads a project at the first request on a file of it, which an editor sends
        // as it opens one.
        let app = root.join("src/App.svelte");
        client.open(&app, APP);
        client.request(
            "textDocument/documentSymbol",
            &json!({ "textDocument": { "uri": uri(&app) } }),
        );
        let mut found = |query: &str| -> Vec<String> {
            let symbols = client.request("workspace/symbol", &json!({ "query": query }));
            let mut found: Vec<String> = (symbols.as_array().into_iter().flatten())
                .filter_map(|symbol| Some(symbol["name"].as_str()?.to_owned()))
                .collect();
            found.sort();
            found
        };
        assert_eq!(found("pick"), expected);
        // The component itself, but not the function its projection is.
        assert_eq!(found("App"), ["App"]);
        assert_eq!(found("render"), Vec::<String>::new());
        assert_eq!(client.exit(), Some(0));
    }
}

#[test]
fn the_settings_turn_the_symbols_of_the_scripts_off() {
    let root = project();
    let off = json!({ "enable": false });
    let (mut client, _) = Client::configured(
        &root,
        json!({ "svelte.plugin": { "typescript": {
            "documentSymbols": off, "workspaceSymbols": off } } }),
    );
    client.asked_for("svelte.plugin");
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let listed = client.request(
        "textDocument/documentSymbol",
        &json!({ "textDocument": { "uri": uri(&app) } }),
    );
    let kinds: Vec<&Value> = (listed.as_array().into_iter().flatten())
        .map(|symbol| &symbol["kind"])
        .collect();
    assert_eq!(kinds, [8, 8, 8, 8, 5], "{listed}");
    let found = client.request("workspace/symbol", &json!({ "query": "pick" }));
    assert_eq!(found, Value::Null);
    assert_eq!(client.exit(), Some(0));
}
