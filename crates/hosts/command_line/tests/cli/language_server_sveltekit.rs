//! The types `rsvelte lsp` shows in `SvelteKit`'s route files, which declare none themselves.

use std::path::Path;

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::typecheck::typecheck_config;

const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"target":"esnext","strict":true,"skipLibCheck":true,"noEmit":true,"allowJs":true,"types":[],
"rootDirs":[".",".svelte-kit/types"]},
"include":["src",".svelte-kit/types/**/$types.d.ts"]}"#;

const TYPES: &str = "export type RequestEvent = { params: { id: string } };\n\
                     export type PageLoadEvent = RequestEvent;\n\
                     export type PageLoad = (event: PageLoadEvent) => unknown;\n";

const PAGE: &str = "export const load = async ({ params }) => {\n\
                    \treturn { id: params.id };\n\
                    };\n";

const SERVER: &str = "export function GET({ params }) {\n\
                      \treturn new Response(params.id);\n\
                      }\n";

fn project() -> Scratch {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    Scratch::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", TSCONFIG),
        ("node_modules/.keep", ""),
        (".svelte-kit/types/src/routes/[id]/$types.d.ts", TYPES),
        ("src/routes/[id]/+page.ts", PAGE),
        ("src/routes/[id]/+server.ts", SERVER),
        // TypeScript leaves out a JavaScript file beside a TypeScript one of its name.
        (".svelte-kit/types/src/routes/js/$types.d.ts", TYPES),
        ("src/routes/js/+server.js", SERVER),
        ("src/lib/server.ts", SERVER),
    ])
}

fn at(path: &Path, line: u64, character: u64) -> Value {
    json!({
        "textDocument": { "uri": uri(path) },
        "position": { "line": line, "character": character },
    })
}

fn range(line: u64, start: u64, end: u64) -> Value {
    json!({ "start": { "line": line, "character": start },
            "end": { "line": line, "character": end } })
}

#[test]
fn a_route_file_shows_the_types_sveltekit_gives_it_at_its_own_places() {
    let root = project();
    let (mut client, _) = Client::start_with(&root, false, &["--typescript-files"]);
    // The declared `params`, and where the next line reads it.
    for (name, text, declared, read) in [
        ("[id]/+page.ts", PAGE, 29, 14),
        ("[id]/+server.ts", SERVER, 22, 21),
        ("js/+server.js", SERVER, 22, 21),
    ] {
        let file = root.join("src/routes").join(name);
        client.open(&file, text);
        let (declared, read) = (range(0, declared, declared + 6), range(1, read, read + 6));
        for place in [&declared, &read] {
            let start = &place["start"];
            let position = at(
                &file,
                start["line"].as_u64().expect("a line"),
                start["character"].as_u64().expect("a character") + 1,
            );
            let hover = client.request("textDocument/hover", &position);
            assert!(
                hover["contents"].to_string().contains("id: string"),
                "{name}: {hover}"
            );
            assert_eq!(&hover["range"], place, "{name}");
            let mut references = position.clone();
            references["context"] = json!({ "includeDeclaration": true });
            let found = client.request("textDocument/references", &references);
            let ranges: Vec<&Value> = (found.as_array().into_iter().flatten())
                .filter(|place| place["uri"] == uri(&file))
                .map(|place| &place["range"])
                .collect();
            assert_eq!(ranges, [&declared, &read], "{name}: {found}");
            let highlights = client.request("textDocument/documentHighlight", &position);
            assert_eq!(highlights[0]["range"], declared, "{name}: {highlights}");
        }
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn an_event_completes_while_the_file_does_not_parse() {
    let root = project();
    let (mut client, _) = Client::start_with(&root, false, &["--typescript-files"]);
    let file = root.join("src/routes/[id]/+page.ts");
    client.open(&file, PAGE);
    client.notify(
        "textDocument/didChange",
        &json!({ "textDocument": { "uri": uri(&file), "version": 2 },
                 "contentChanges": [{ "text": PAGE.replace("params.id }", "params. }") }] }),
    );
    let completion = client.request("textDocument/completion", &at(&file, 1, 21));
    let labels: Vec<&str> = (completion["items"].as_array().into_iter().flatten())
        .filter_map(|item| item["label"].as_str())
        .collect();
    assert_eq!(labels, ["id"]);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_colors_of_a_route_files_names_are_at_its_own_places() {
    let root = project();
    let (mut client, _) = Client::start_with(&root, false, &["--typescript-files"]);
    // The places in a file that gets no types are the checker's own.
    let [plain, route] = ["src/lib/server.ts", "src/routes/[id]/+server.ts"].map(|name| {
        let file = root.join(name);
        client.open(&file, SERVER);
        let tokens = client.request(
            "textDocument/semanticTokens/full",
            &json!({ "textDocument": { "uri": uri(&file) } }),
        );
        colored(&tokens)
    });
    assert!(plain.starts_with(&["GET", "params"]), "{plain:?}");
    // `id` has a color once `params` has a type.
    assert_eq!(route, [plain, vec!["id"]].concat());
    assert_eq!(client.exit(), Some(0));
}

/// The names of [`SERVER`] that `tokens` color.
fn colored(tokens: &Value) -> Vec<&'static str> {
    let data: Vec<u64> = (tokens["data"].as_array().into_iter().flatten())
        .filter_map(Value::as_u64)
        .collect();
    let (mut line, mut character) = (0, 0);
    let lines: Vec<&str> = SERVER.lines().collect();
    (data.as_chunks::<5>().0.iter())
        .map(|token| {
            character = if token[0] == 0 { character } else { 0 } + token[1] as usize;
            line += token[0] as usize;
            &lines[line][character..character + token[2] as usize]
        })
        .collect()
}
