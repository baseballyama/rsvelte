//! What `rsvelte lsp` highlights and renames in a component's markup without a type checker.

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};

const APP: &str = "<h1>a</h1>\n{#if a}\n\t<p>b</p>\n{:else}\n\tc\n{/if}\n<Button></Button>\n";

fn range(line: u32, start: u32, end: u32) -> Value {
    json!({ "start": { "line": line, "character": start }, "end": { "line": line, "character": end } })
}

#[test]
fn tags_and_blocks_are_highlighted_and_an_element_is_renamed_in_both_tags() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(
        initialized["capabilities"]["renameProvider"]["prepareProvider"],
        true
    );
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let mut ask = |method: &str, line: u32, character: u32| {
        client.request(
            method,
            &json!({ "textDocument": { "uri": uri(&app) }, "newName": "h2",
                     "position": { "line": line, "character": character } }),
        )
    };
    let highlight = "textDocument/documentHighlight";
    let read = |range: Value| json!({ "range": range, "kind": 2 });
    assert_eq!(
        ask(highlight, 0, 8),
        json!([read(range(0, 1, 3)), read(range(0, 7, 9))])
    );
    assert_eq!(
        ask(highlight, 5, 2),
        json!([
            read(range(1, 1, 4)),
            read(range(3, 1, 6)),
            read(range(5, 1, 4))
        ])
    );
    assert_eq!(ask("textDocument/prepareRename", 0, 8), range(0, 7, 9));
    let edit = |range: Value| json!({ "range": range, "newText": "h2" });
    assert_eq!(
        ask("textDocument/rename", 0, 2)["changes"][uri(&app)],
        json!([edit(range(0, 1, 3)), edit(range(0, 7, 9))])
    );
    // A component's name is TypeScript's.
    assert_eq!(ask("textDocument/prepareRename", 6, 2), Value::Null);
    assert_eq!(client.exit(), Some(0));
}
