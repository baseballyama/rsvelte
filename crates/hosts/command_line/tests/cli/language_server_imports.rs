//! The imports that code actions and completions add to a component without a script.

use std::path::Path;

use serde_json::{Value, json};

use crate::language_server::{Client, uri};
use crate::language_server_typescript::project;

/// What the quick fix that imports `double`, called on the first line of `text`, inserts and
/// where, in the new component `file`.
fn fix(client: &mut Client, file: &Path, text: &str) -> Value {
    client.open(file, text);
    let character = text.find("double").expect("a call");
    let range = json!({ "start": { "line": 0, "character": character },
                        "end": { "line": 0, "character": character + 6 } });
    let missing = json!({ "range": range, "severity": 1, "code": 2304,
                          "source": "ts", "message": "Cannot find name 'double'." });
    let actions = client.request(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(file) }, "range": range,
                 "context": { "diagnostics": [missing], "only": ["quickfix"] } }),
    );
    let import = (actions.as_array().into_iter().flatten())
        .find(|action| action["title"] == "Add import from \"./math\"")
        .unwrap_or_else(|| panic!("{actions}"));
    import["edit"]["changes"][uri(file)].clone()
}

fn at_start(text: &str) -> Value {
    let start = json!({ "line": 0, "character": 0 });
    json!([{ "range": { "start": start, "end": start }, "newText": text }])
}

#[test]
fn an_import_gets_a_script_in_a_component_without_one() {
    let root = project();
    for (language, start_tag) in [("none", "<script>"), ("ts", "<script lang=\"ts\">")] {
        let settings = json!({ "svelte.plugin": {
            "svelte": { "defaultScriptLanguage": language } } });
        let (mut client, _) = Client::configured(&root, settings);
        client.asked_for("svelte.plugin");
        for (name, text, indentation, line_end) in [
            ("Flat", "<p>{double(1)}</p>\n", "\t", "\n"),
            (
                "Spaces",
                "<p>{double(1)}</p>\n<ul>\n  <li />\n</ul>\n",
                "  ",
                "\n",
            ),
            ("Windows", "<p>{double(1)}</p>\r\n", "\t", "\r\n"),
        ] {
            let file = root.join(format!("src/{name}.svelte"));
            std::fs::write(&file, text).expect("write the component");
            let import = format!("{indentation}import {{ double }} from \"./math\";");
            let script = [start_tag, &import, "</script>", "", ""].join(line_end);
            assert_eq!(fix(&mut client, &file, text), at_start(&script), "{name}");
        }
        assert_eq!(client.exit(), Some(0));
    }
}

#[test]
fn a_completed_import_goes_in_a_script_as_a_fixed_one_does() {
    let root = project();
    let (mut client, _) = Client::start(&root, false);
    for (name, text, line, expected) in [
        (
            "Without",
            "<p>{doubl}</p>\n",
            0,
            "<script>\n\timport { double } from \"./math\";\n</script>\n\n",
        ),
        (
            "With",
            "<script>\n  const x = 1;\n</script>\n<p>{doubl}</p>\n",
            3,
            "\n  import { double } from \"./math\";\n",
        ),
    ] {
        let file = root.join(format!("src/{name}.svelte"));
        std::fs::write(&file, text).expect("write the component");
        client.open(&file, text);
        let list = client.request(
            "textDocument/completion",
            &json!({ "textDocument": { "uri": uri(&file) },
                     "position": { "line": line, "character": 7 } }),
        );
        let item = (list["items"].as_array().into_iter().flatten())
            .find(|item| item["label"] == "double")
            .unwrap_or_else(|| panic!("{name}: {list}"));
        let resolved = client.request("completionItem/resolve", item);
        let edits = &resolved["additionalTextEdits"];
        assert_eq!(edits[0]["newText"], expected, "{name}: {edits}");
    }
    assert_eq!(client.exit(), Some(0));
}
