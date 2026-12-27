//! TypeScript's features in TypeScript and JavaScript files, which `rsvelte lsp
//! --typescript-files` offers to an editor that runs no other TypeScript server, and what it adds
//! beside one.

use std::path::Path;

use rsvelte_test_harness::NodePackages;
use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::typecheck::{link, typecheck_config};

const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"target":"esnext","strict":true,"skipLibCheck":true,"noEmit":true,"allowJs":true,"types":[]},
"include":["src"]}"#;

const BUTTON: &str = "<script lang=\"ts\">\n\
                      \timport { double } from './math';\n\
                      \tlet { label }: { label: string } = $props();\n\
                      </script>\n\
                      \n\
                      <button>{label} {double(1)}</button>\n";

const MATH: &str = "export function double(n: number): number {\n\treturn n * 2;\n}\n";

const MAIN: &str = "import { mount } from 'svelte';\n\
                    import Button from './Button.svelte';\n\
                    mount(Button, { target: document.body, props: { label: 'x' } });\n";

fn project() -> Scratch {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let root = Scratch::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", TSCONFIG),
        ("node_modules/.keep", ""),
        ("src/Button.svelte", BUTTON),
        ("src/math.ts", MATH),
        ("src/main.ts", MAIN),
        ("src/script.js", MAIN),
    ]);
    link(
        NodePackages::locate().package("svelte"),
        root.join("node_modules/svelte"),
    );
    root
}

fn at(path: &Path, line: u64, character: u64) -> Value {
    json!({
        "textDocument": { "uri": uri(path) },
        "position": { "line": line, "character": character },
    })
}

#[test]
fn a_script_gets_the_types_of_the_components_it_imports() {
    let root = project();
    let (mut client, _) = Client::start_with(&root, false, &["--typescript-files"]);
    let button = uri(&root.join("src/Button.svelte"));
    for name in ["src/main.ts", "src/script.js"] {
        let file = root.join(name);
        client.open(&file, MAIN);
        let hover = client.request("textDocument/hover", &at(&file, 2, 8));
        let contents = hover["contents"].to_string();
        assert!(
            contents.contains("const Button: Component<"),
            "{name}: {hover}"
        );
        let definition = client.request("textDocument/definition", &at(&file, 2, 8));
        assert_eq!(definition[0]["uri"], button, "{name}: {definition}");
        let completion = client.request("textDocument/completion", &at(&file, 2, 48));
        let labels: Vec<&str> = (completion["items"].as_array().into_iter().flatten())
            .filter_map(|item| item["label"].as_str())
            .collect();
        // In JavaScript, the words of the file follow.
        assert_eq!(labels.first(), Some(&"label"), "{name}: {labels:?}");
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_component_that_a_script_does_not_import_yet_completes_with_its_import() {
    let root = project();
    let (mut client, _) = Client::start_with(&root, false, &["--typescript-files"]);
    let file = root.join("src/other.ts");
    client.open(&file, "export const b = Butt\n");
    let completion = client.request("textDocument/completion", &at(&file, 0, 21));
    let items = || completion["items"].as_array().into_iter().flatten();
    // The names of the projections and their helpers are not the project's.
    let helper = items().find(|item| (item["label"].as_str()).is_some_and(|l| l.contains("__")));
    assert_eq!(helper, None);
    let button = items()
        .find(|item| item["label"] == "Button")
        .expect("the component");
    let resolved = client.request("completionItem/resolve", button);
    assert_eq!(
        resolved["additionalTextEdits"][0]["newText"],
        "import Button from \"./Button.svelte\";\n\n",
        "{resolved}"
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_rename_in_a_script_reaches_the_components_that_use_the_name() {
    let root = project();
    let (mut client, _) = Client::start_with(&root, false, &["--typescript-files"]);
    let math = root.join("src/math.ts");
    client.open(&math, MATH);
    let mut parameters = at(&math, 0, 18);
    parameters["newName"] = json!("twice");
    let edit = client.request("textDocument/rename", &parameters);
    let places: Vec<&Value> = (edit["changes"][uri(&root.join("src/Button.svelte"))].as_array())
        .into_iter()
        .flatten()
        .map(|edit| &edit["range"]["start"])
        .collect();
    assert_eq!(
        places,
        [
            &json!({ "line": 1, "character": 10 }),
            &json!({ "line": 5, "character": 17 }),
        ],
        "{edit}"
    );
    assert_eq!(client.exit(), Some(0));
}

/// An editor whose own TypeScript answers in scripts, and asks for what that one cannot give.
fn beside_typescript(root: &Path) -> Client {
    let options = json!({ "typescriptFiles": "components" });
    Client::configured_with(root, json!({}), &options).0
}

#[test]
fn beside_another_typescript_a_script_gets_only_what_lies_in_a_component() {
    let root = project();
    let mut client = beside_typescript(&root);
    let (main, math) = (root.join("src/main.ts"), root.join("src/math.ts"));
    let button = uri(&root.join("src/Button.svelte"));
    client.open(&main, MAIN);
    client.open(&math, MATH);
    // `Button`, then `mount`, which svelte's types declare.
    let hover = client.request("textDocument/hover", &at(&main, 2, 8));
    let contents = hover["contents"].to_string();
    assert!(contents.contains("const Button: Component<"), "{hover}");
    assert!(!contents.contains("__SvelteComponent_"), "{hover}");
    assert_eq!(
        client.request("textDocument/hover", &at(&main, 2, 2)),
        Value::Null
    );
    let mut places = |method: &str, parameters: &Value| -> Vec<String> {
        let found = client.request(method, parameters);
        (found.as_array().into_iter().flatten())
            .filter_map(|place| Some(place["uri"].as_str()?.to_owned()))
            .collect()
    };
    let definition = "textDocument/definition";
    assert_eq!(
        places(definition, &at(&main, 2, 8)),
        std::slice::from_ref(&button)
    );
    assert_eq!(places(definition, &at(&main, 2, 2)), Vec::<String>::new());
    let mut references = at(&math, 0, 18);
    references["context"] = json!({ "includeDeclaration": true });
    assert_eq!(
        places("textDocument/references", &references),
        [button.clone(), button]
    );
    let highlights = client.request("textDocument/documentHighlight", &at(&main, 2, 8));
    assert_eq!(highlights, Value::Null);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn beside_another_typescript_a_rename_answers_only_where_it_changes_a_component() {
    let root = project();
    let mut client = beside_typescript(&root);
    let math = root.join("src/math.ts");
    client.open(&math, MATH);
    let mut rename = |character: u64| {
        let mut parameters = at(&math, 0, character);
        parameters["newName"] = json!("renamed");
        client.request("textDocument/rename", &parameters)
    };
    // `double`, with its place in the script, since the editor takes one server's edit.
    let changes = rename(18)["changes"].clone();
    for file in ["src/math.ts", "src/Button.svelte"] {
        assert!(changes[uri(&root.join(file))].is_array(), "{changes}");
    }
    // The parameter `n`, which no component sees.
    assert_eq!(rename(23), Value::Null);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn beside_another_typescript_a_script_completes_only_the_exports_of_components() {
    let root = project();
    let mut client = beside_typescript(&root);
    let file = root.join("src/other.ts");
    client.open(&file, "export const b = Butt\n");
    let completion = client.request("textDocument/completion", &at(&file, 0, 21));
    let sources: Vec<&Value> = (completion["items"].as_array().into_iter().flatten())
        .map(|item| &item["data"]["source"])
        .collect();
    assert_eq!(sources, [&json!("./Button.svelte")], "{completion}");
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn an_editor_that_says_nothing_gets_no_answer_in_a_script() {
    let root = project();
    let (mut client, _) = Client::start(&root, false);
    let main = root.join("src/main.ts");
    client.open(&main, MAIN);
    let hover = client.request("textDocument/hover", &at(&main, 2, 8));
    assert_eq!(hover, Value::Null);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn typescript_files_and_no_typescript_are_a_usage_error() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rsvelte"))
        .args(["lsp", "--typescript-files", "--no-typescript"])
        .output()
        .expect("run CLI");
    assert_eq!(output.status.code(), Some(2));
}
