//! The quick fixes of `rsvelte lsp` that the official Svelte language server offers too.

use serde_json::json;

use crate::Scratch;
use crate::language_server::{Client, uri};

#[test]
fn a_compiler_warning_is_ignored_with_a_comment_as_the_official_language_server_does() {
    const APP: &str = "<div>\n\t<img src=\"a.png\" />\n</div>\n";
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    let kinds = &initialized["capabilities"]["codeActionProvider"]["codeActionKinds"];
    assert!(
        (kinds.as_array().expect("kinds")).contains(&json!("quickfix")),
        "{kinds}"
    );
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let range = json!({ "start": { "line": 1, "character": 1 },
                        "end": { "line": 1, "character": 20 } });
    let warning = json!({ "range": range, "severity": 2, "code": "a11y_missing_attribute",
                          "source": "rsvelte", "message": "`<img>` element should have an alt attribute" });
    let fixes = client.request(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(&app) }, "range": range,
                 "context": { "diagnostics": [warning], "only": ["quickfix"] } }),
    );
    let at = json!({ "line": 1, "character": 0 });
    assert_eq!(
        fixes,
        json!([{
            "title": "(svelte) Disable a11y_missing_attribute for this line",
            "kind": "quickfix",
            "diagnostics": [warning],
            "edit": { "changes": { uri(&app): [{
                "range": { "start": at, "end": at },
                "newText": "\t<!-- svelte-ignore a11y_missing_attribute -->\n",
            }] } },
        }]),
    );
    // A TypeScript error takes no such fix.
    let error = json!({ "range": range, "severity": 1, "code": 2322, "source": "ts",
                        "message": "Type 'string' is not assignable to type 'number'." });
    let none = client.request(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(&app) }, "range": range,
                 "context": { "diagnostics": [error], "only": ["quickfix"] } }),
    );
    assert_eq!(none, json!(null));
    client.exit();
}
