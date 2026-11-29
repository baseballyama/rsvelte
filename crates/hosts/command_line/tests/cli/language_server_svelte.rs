//! The editor features of `rsvelte lsp` that read a component's markup.

use serde_json::json;

use crate::Scratch;
use crate::language_server::{Client, uri};

const APP: &str = "<script>\n\tlet a = 1;\n</script>\n\n<!--\n\tnote\n-->\n<p>\n\t{a}\n</p>\n";

#[test]
fn a_component_folds_where_the_official_language_server_folds_it() {
    let root = Scratch::new(&[("src/App.svelte", APP), ("src/main.ts", "export {};\n")]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(initialized["capabilities"]["foldingRangeProvider"], true);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let folded = client.request(
        "textDocument/foldingRange",
        &json!({ "textDocument": { "uri": uri(&app) } }),
    );
    // What svelte-language-server 0.18.6 answers an editor that folds whole lines.
    assert_eq!(
        folded,
        json!([
            { "startLine": 0, "endLine": 1 },
            { "startLine": 4, "endLine": 6, "kind": "comment" },
            { "startLine": 7, "endLine": 8 },
        ]),
    );
    let main = root.join("src/main.ts");
    client.open(&main, "export {};\n");
    let other = client.request(
        "textDocument/foldingRange",
        &json!({ "textDocument": { "uri": uri(&main) } }),
    );
    assert_eq!(other, json!(null));
    client.exit();
}

#[test]
fn a_component_lists_its_elements_as_the_official_language_server_does() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(initialized["capabilities"]["documentSymbolProvider"], true);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let listed = client.request(
        "textDocument/documentSymbol",
        &json!({ "textDocument": { "uri": uri(&app) } }),
    );
    let range = |start: [u32; 2], end: [u32; 2]| {
        json!({ "start": { "line": start[0], "character": start[1] },
                "end": { "line": end[0], "character": end[1] } })
    };
    // A client without nested symbols gets the list the official server's HTML part makes.
    assert_eq!(
        listed,
        json!([
            { "name": "script", "kind": 8, "containerName": "",
              "location": { "uri": uri(&app), "range": range([0, 0], [2, 9]) } },
            { "name": "p", "kind": 8, "containerName": "",
              "location": { "uri": uri(&app), "range": range([7, 0], [9, 4]) } },
        ]),
    );
    client.exit();
}

#[test]
fn an_element_shows_the_documentation_the_official_language_server_shows() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(initialized["capabilities"]["hoverProvider"], true);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let hover = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "textDocument/hover",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "position": { "line": line, "character": character } }),
        )
    };
    let shown = hover(&mut client, 7, 1);
    // A client that does not say it shows markdown gets plain text.
    assert_eq!(shown["contents"]["kind"], "plaintext");
    let value = shown["contents"]["value"].as_str().expect("a text");
    assert!(
        value.ends_with(
            "MDN Reference: https://developer.mozilla.org/docs/Web/HTML/Reference/Elements/p"
        ),
        "{value}"
    );
    assert_eq!(
        shown["range"],
        json!({ "start": { "line": 7, "character": 1 }, "end": { "line": 7, "character": 2 } }),
    );
    // In an expression, the markup has nothing to show, and the checker is off.
    assert_eq!(hover(&mut client, 8, 2), json!(null));
    client.exit();
}
