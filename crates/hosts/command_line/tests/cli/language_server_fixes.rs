//! The quick fixes and refactorings of `rsvelte lsp` that the official Svelte language server
//! offers too.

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

#[test]
fn selected_markup_is_extracted_to_a_component_as_the_official_language_server_does() {
    const APP: &str = "<script>\n\timport A from './A.svelte';\n</script>\n\n<A />\n<p>a</p>\n";
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let range = json!({ "start": { "line": 5, "character": 0 },
                        "end": { "line": 5, "character": 8 } });
    let edit = client.request(
        "$/extractComponent",
        &json!({ "uri": uri(&app), "range": range, "filePath": "parts/Para" }),
    );
    let created = uri(&root.join("src/parts/Para.svelte"));
    let start = json!({ "line": 0, "character": 0 });
    let import = json!({ "line": 0, "character": 8 });
    assert_eq!(
        edit,
        json!({ "documentChanges": [
            { "textDocument": { "uri": uri(&app), "version": null },
              "edits": [
                  { "range": range, "newText": "<Para></Para>" },
                  { "range": { "start": import, "end": import },
                    "newText": "\n  import Para from './parts/Para.svelte';\n" },
              ] },
            { "kind": "create", "uri": created, "options": { "overwrite": true } },
            { "textDocument": { "uri": created, "version": null },
              "edits": [{ "range": { "start": start, "end": start },
                          "newText": "<script>\n\timport A from '../A.svelte';\n</script>\n\n<p>a</p>\n\n" }] },
        ] }),
    );
    client.exit();
}
