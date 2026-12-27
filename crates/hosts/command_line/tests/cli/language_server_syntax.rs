//! The completions and hovers of Svelte's own syntax.

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};

const APP: &str = "{#if true}\n\t<p>a</p>\n{/if}\n";

fn at(path: &std::path::Path, line: u32, character: u32) -> Value {
    json!({ "textDocument": { "uri": uri(path) },
            "position": { "line": line, "character": character } })
}

#[test]
fn a_block_completes_as_an_editor_closes_its_brace() {
    let typed = "{#if true}\n\t{#}\n{/if}\n";
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let app = root.join("src/App.svelte");
    client.open(&app, typed);
    let offered = client.request("textDocument/completion", &at(&app, 1, 3));
    let items = offered["items"].as_array().expect("items");
    let labels: Vec<&Value> = items.iter().map(|item| &item["label"]).collect();
    assert_eq!(
        labels,
        ["if", "each", "await :then", "await then", "key", "snippet"]
    );
    let item = &items[0];
    assert_eq!(item["kind"], 14);
    assert_eq!(item["preselect"], true);
    assert_eq!(item["insertTextFormat"], 2);
    assert_eq!(
        item["textEdit"],
        json!({ "range": { "start": { "line": 1, "character": 3 },
                           "end": { "line": 1, "character": 3 } },
                "newText": "if $1}\n\t$2\n{/if" })
    );
    assert_eq!(client.request("completionItem/resolve", item), *item);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_hover_over_a_block_says_what_it_does() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let shown = client.request("textDocument/hover", &at(&app, 2, 2));
    assert_eq!(shown["contents"]["kind"], "markdown");
    let value = shown["contents"]["value"].as_str().expect("documentation");
    assert!(value.starts_with("`{#if ...}`"), "{value}");
    assert_eq!(
        shown["range"],
        json!({ "start": { "line": 2, "character": 1 }, "end": { "line": 2, "character": 4 } })
    );
    assert_eq!(client.exit(), Some(0));
}
