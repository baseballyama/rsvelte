//! The snippets and the `SvelteKit` route files of the official Svelte extension, which `rsvelte
//! lsp` serves.

use serde_json::json;

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::language_server_svelte::APP;

#[test]
fn a_sveltekit_export_completes_in_a_script_as_the_official_extensions_snippet() {
    const ROUTE: &str = "import type { PageLoad } from './$types';\n\nkitL";
    let root = Scratch::new(&[("src/routes/+page.ts", ROUTE)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let route = root.join("src/routes/+page.ts");
    client.open(&route, ROUTE);
    let offered = client.request(
        "textDocument/completion",
        &json!({ "textDocument": { "uri": uri(&route) },
                 "position": { "line": 2, "character": 4 } }),
    );
    let items = offered["items"].as_array().expect("items");
    let labels: Vec<&str> = (items.iter())
        .filter_map(|item| item["label"].as_str())
        .collect();
    assert_eq!(
        labels,
        ["kitEndpoint", "kitActions", "kitLoad", "kitParamMatcher"]
    );
    assert_eq!(items[2]["kind"], 15);
    assert_eq!(items[2]["insertTextFormat"], 2);
    assert_eq!(
        items[2]["textEdit"]["range"],
        json!({ "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 4 } }),
    );
    client.exit();
}

#[test]
fn a_block_surrounds_a_selection_in_markup_as_the_official_extensions_snippet() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    let kinds = &initialized["capabilities"]["codeActionProvider"]["codeActionKinds"];
    assert!(
        (kinds.as_array().expect("kinds")).contains(&json!("refactor.rewrite")),
        "{kinds}"
    );
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let actions = |client: &mut Client, start: [u32; 2], end: [u32; 2]| {
        client.request(
            "textDocument/codeAction",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "range": { "start": { "line": start[0], "character": start[1] },
                                "end": { "line": end[0], "character": end[1] } },
                     "context": { "diagnostics": [] } }),
        )
    };
    // The `<p>` element: an editor without snippet edits gets each block with its placeholders.
    let surround = actions(&mut client, [7, 0], [10, 0]);
    let listed = surround.as_array().expect("actions");
    let titles: Vec<&str> = (listed.iter())
        .filter_map(|action| action["title"].as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Surround with if block",
            "Surround with await block",
            "Surround with await block without pending state",
            "Surround with each block",
            "Surround with key block",
            "Surround with snippet block",
        ]
    );
    assert_eq!(listed[0]["kind"], "refactor.rewrite");
    assert_eq!(
        listed[0]["edit"]["changes"][uri(&app)],
        json!([{ "range": { "start": { "line": 7, "character": 0 },
                            "end": { "line": 9, "character": 4 } },
                 "newText": "{#if condition}\n\t<p>\n\t\t{a}\n\t</p>\n{/if}" }]),
    );
    // In the script, nothing.
    assert_eq!(actions(&mut client, [1, 1], [1, 6]), json!(null));
    client.exit();
}

#[test]
fn route_files_are_created_with_the_text_the_official_extension_writes() {
    let root = Scratch::new(&[
        ("tsconfig.json", "{}"),
        (
            "package.json",
            r#"{ "devDependencies": { "@sveltejs/kit": "^2.20.0" } }"#,
        ),
        ("src/routes/about/+page.svelte", "<p>kept</p>\n"),
    ]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let about = root.join("src/routes/about");
    let edit = client.request(
        "$/createSvelteKitFiles",
        &json!({ "directory": uri(&about), "files": ["page", "pageServerLoad"] }),
    );
    // The page exists, so only the server's load is created, in TypeScript with `satisfies`.
    let created = uri(&about.join("+page.server.ts"));
    let start = json!({ "line": 0, "character": 0 });
    assert_eq!(
        edit,
        json!({ "documentChanges": [
            { "kind": "create", "uri": created,
              "options": { "overwrite": false, "ignoreIfExists": true } },
            { "textDocument": { "uri": created, "version": null },
              "edits": [{ "range": { "start": start, "end": start },
                          "newText": "import type { PageServerLoad } from './$types';\n\nexport const load = (async () => {\n    return {};\n}) satisfies PageServerLoad;" }] },
        ] }),
    );
    client.exit();
}
