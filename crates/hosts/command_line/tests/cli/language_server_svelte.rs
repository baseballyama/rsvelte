//! The editor features of `rsvelte lsp` that read a component's markup.

use serde_json::json;

use crate::Scratch;
use crate::language_server::{Client, uri};

pub(crate) const APP: &str = concat!(
    "<script>\n\tlet a = 1;\n</script>\n\n<!--\n\tnote\n-->\n<p>\n\t{a}\n</p>\n\n",
    "<style>\n\tp {\n\t\tcolor: red;\n\t}\n</style>\n",
);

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
    // What svelte-language-server 0.18.6 answers an editor that folds whole lines: the markup's
    // ranges, then the style sheet's.
    assert_eq!(
        folded,
        json!([
            { "startLine": 0, "endLine": 1 },
            { "startLine": 4, "endLine": 6, "kind": "comment" },
            { "startLine": 7, "endLine": 8 },
            { "startLine": 11, "endLine": 14 },
            { "startLine": 12, "endLine": 13 },
        ]),
    );
    // Then those of the code and the blocks.
    let code =
        "<script>\n\timport a from 'a';\n\timport b from 'b';\n</script>\n\n{#if a}\n\tb\n{/if}\n";
    let other = root.join("src/Other.svelte");
    client.open(&other, code);
    let folded = client.request(
        "textDocument/foldingRange",
        &json!({ "textDocument": { "uri": uri(&other) } }),
    );
    assert_eq!(
        folded,
        json!([
            { "startLine": 0, "endLine": 2 },
            { "startLine": 1, "endLine": 2, "kind": "imports" },
            { "startLine": 5, "endLine": 6 },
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
    // A client without nested symbols gets the list the official server's HTML and CSS parts make.
    assert_eq!(
        listed,
        json!([
            { "name": "script", "kind": 8, "containerName": "",
              "location": { "uri": uri(&app), "range": range([0, 0], [2, 9]) } },
            { "name": "p", "kind": 8, "containerName": "",
              "location": { "uri": uri(&app), "range": range([7, 0], [9, 4]) } },
            { "name": "style", "kind": 8, "containerName": "",
              "location": { "uri": uri(&app), "range": range([11, 0], [15, 8]) } },
            { "name": "p", "kind": 5, "containerName": "style",
              "location": { "uri": uri(&app), "range": range([12, 1], [14, 2]) } },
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

#[test]
fn a_style_sheet_shows_what_the_official_language_server_shows() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let hover = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "textDocument/hover",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "position": { "line": line, "character": character } }),
        )
    };
    let range = |start: [u32; 2], end: [u32; 2]| {
        json!({ "start": { "line": start[0], "character": start[1] },
                "end": { "line": end[0], "character": end[1] } })
    };
    // What svelte-language-server 0.18.6 answers a client that shows no markdown: a selector's
    // element and specificity, and a property's documentation over its declaration.
    assert_eq!(
        hover(&mut client, 12, 1),
        json!({
            "contents": [
                "<p>",
                concat!(
                    "[Selector Specificity]",
                    "(https://developer.mozilla.org/docs/Web/CSS/Specificity)",
                    ": (0, 0, 1)",
                ),
            ],
            "range": range([12, 1], [12, 2]),
        }),
    );
    assert_eq!(
        hover(&mut client, 13, 2),
        json!({
            "contents": {
                "kind": "plaintext",
                "value": "Sets the color of an element's text\n\nWidely available across major \
                          browsers (Baseline since 2015)\n\nSyntax: <color>\n\nMDN Reference: \
                          https://developer.mozilla.org/docs/Web/CSS/Reference/Properties/color",
            },
            "range": range([13, 2], [13, 12]),
        }),
    );
    // Between the selector and its block, the server's CSS part shows nothing.
    assert_eq!(hover(&mut client, 12, 3), json!(null));
    client.exit();
}

#[test]
fn an_element_completes_as_the_official_language_server_completes_it() {
    const TYPED: &str = "<div>\n\t<d\n</div>\n";
    let root = Scratch::new(&[("src/App.svelte", APP), ("src/Typed.svelte", TYPED)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    let provider = &initialized["capabilities"]["completionProvider"];
    assert_eq!(
        provider["triggerCharacters"],
        json!([
            ".", ":", "<", "\"", "=", "/", ">", "*", "#", "$", "+", "^", "(", "[", "@", "-", "|"
        ])
    );
    let app = root.join("src/App.svelte");
    let typed = root.join("src/Typed.svelte");
    client.open(&app, APP);
    client.open(&typed, TYPED);
    let complete = |client: &mut Client, path: &std::path::Path, line: u32, character: u32| {
        client.request(
            "textDocument/completion",
            &json!({ "textDocument": { "uri": uri(path) },
                     "position": { "line": line, "character": character } }),
        )
    };
    // After the `<` of `<p>`: every element and four with a language, as the official server. The
    // editor asks again as a name is typed, which may be a component's.
    let offered = complete(&mut client, &app, 7, 1);
    assert_eq!(offered["isIncomplete"], true);
    let items = offered["items"].as_array().expect("items");
    assert_eq!(items.len(), 131);
    assert_eq!(items[0]["label"], "html");
    assert_eq!(
        items[0]["textEdit"],
        json!({ "range": { "start": { "line": 7, "character": 1 },
                           "end": { "line": 7, "character": 2 } },
                "newText": "html" }),
    );
    // A component being typed, which only the loose parser reads, completes too.
    let offered = complete(&mut client, &typed, 1, 3);
    assert_eq!(offered["isIncomplete"], false);
    let items = offered["items"].as_array().expect("items");
    assert_eq!(items.len(), 131);
    assert_eq!(
        items[0]["textEdit"]["range"],
        json!({ "start": { "line": 1, "character": 2 }, "end": { "line": 1, "character": 3 } }),
    );
    // Each item comes whole, so its resolve is itself.
    let item = items[0].clone();
    assert_eq!(client.request("completionItem/resolve", &item), item);
    // At `color` in the style sheet: only the CSS part answers, with every property.
    let offered = complete(&mut client, &app, 13, 2);
    let items = offered["items"].as_array().expect("items");
    assert_eq!(items.len(), 888);
    assert_eq!(items[0]["label"], "additive-symbols");
    assert_eq!(
        items[0]["textEdit"],
        json!({ "range": { "start": { "line": 13, "character": 2 },
                           "end": { "line": 13, "character": 7 } },
                "newText": "additive-symbols" }),
    );
    let item = items[0].clone();
    assert_eq!(client.request("completionItem/resolve", &item), item);
    client.exit();
}

#[test]
fn a_style_sheet_shows_its_colors_as_the_official_language_server_does() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(initialized["capabilities"]["colorProvider"], true);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let range = |start: [u32; 2], end: [u32; 2]| {
        json!({ "start": { "line": start[0], "character": start[1] },
                "end": { "line": end[0], "character": end[1] } })
    };
    let red = range([13, 9], [13, 12]);
    assert_eq!(
        client.request(
            "textDocument/documentColor",
            &json!({ "textDocument": { "uri": uri(&app) } }),
        ),
        json!([{ "color": { "red": 1.0, "green": 0.0, "blue": 0.0, "alpha": 1.0 }, "range": red }]),
    );
    let present = |client: &mut Client, range: &serde_json::Value| {
        client.request(
            "textDocument/colorPresentation",
            &json!({ "textDocument": { "uri": uri(&app) }, "range": range,
                     "color": { "red": 1, "green": 0, "blue": 0, "alpha": 0.3 } }),
        )
    };
    // The alpha stays the editor's number, which `f32` would make 0.30000001192092896.
    let ways = present(&mut client, &red);
    let labels: Vec<&str> = (ways.as_array().expect("ways").iter())
        .map(|way| way["label"].as_str().expect("label"))
        .collect();
    assert_eq!(
        labels,
        [
            "rgba(255, 0, 0, 0.3)",
            "#ff00004d",
            "hsla(0, 100%, 50%, 0.3)",
            "hwb(0 0% 0% / 0.3)",
            "lab(53.23% 80.11 67.22 / 0.3)",
            "lch(53.23% 104.58 40 / 0.3)",
            "oklab(62.793% 0.22489 0.1258 / 0.3)",
            "oklch(62.793% 0.25768 29.223 / 0.3)",
        ],
    );
    assert_eq!(
        ways[0]["textEdit"],
        json!({ "range": red, "newText": "rgba(255, 0, 0, 0.3)" })
    );
    // Outside the style sheet, the server writes no color.
    assert_eq!(present(&mut client, &range([8, 1], [8, 4])), json!([]));
    client.exit();
}

#[test]
fn a_style_sheet_highlights_as_the_official_language_server_does() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(
        initialized["capabilities"]["documentHighlightProvider"],
        true
    );
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let highlight = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "textDocument/documentHighlight",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "position": { "line": line, "character": character } }),
        )
    };
    let range = |start: [u32; 2], end: [u32; 2]| {
        json!({ "start": { "line": start[0], "character": start[1] },
                "end": { "line": end[0], "character": end[1] } })
    };
    // A rule's selector is where it is written; a property's name is read.
    assert_eq!(
        highlight(&mut client, 12, 1),
        json!([{ "range": range([12, 1], [12, 2]), "kind": 3 }]),
    );
    assert_eq!(
        highlight(&mut client, 13, 2),
        json!([{ "range": range([13, 2], [13, 7]), "kind": 2 }]),
    );
    // Outside the style sheet the CSS part answers nothing, and no other part runs here.
    assert_eq!(highlight(&mut client, 8, 2), json!(null));
    client.exit();
}

#[test]
fn a_component_grows_a_selection_as_the_official_language_server_does() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(initialized["capabilities"]["selectionRangeProvider"], true);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let ranges = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "textDocument/selectionRange",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "positions": [{ "line": line, "character": character }] }),
        )
    };
    // Each range from the innermost out, as svelte-language-server 0.18.6 gives them.
    let outward = [
        [13, 2, 13, 7],
        [13, 2, 13, 12],
        [12, 4, 14, 1],
        [12, 3, 14, 2],
        [12, 1, 14, 2],
    ];
    let expected = outward
        .iter()
        .rev()
        .fold(None, |parent, &[sl, sc, el, ec]| {
            let mut range = json!({ "range": { "start": { "line": sl, "character": sc },
                                           "end": { "line": el, "character": ec } } });
            if let Some(parent) = parent {
                range["parent"] = parent;
            }
            Some(range)
        });
    assert_eq!(ranges(&mut client, 13, 2), json!([expected]));
    // In the markup, the `{a}` and the paragraph around it.
    let markup = json!({ "range": { "start": { "line": 8, "character": 2 },
                                    "end": { "line": 8, "character": 3 } },
                         "parent": { "range": { "start": { "line": 8, "character": 1 },
                                                "end": { "line": 8, "character": 4 } },
                                     "parent": { "range": { "start": { "line": 7, "character": 0 },
                                                            "end": { "line": 9, "character": 4 } } } } });
    assert_eq!(ranges(&mut client, 8, 2), json!([markup]));
    // A script is another part's to answer, and no other part runs here.
    assert_eq!(ranges(&mut client, 1, 2), json!(null));
    client.exit();
}

#[test]
fn a_component_links_an_elements_tag_names_as_the_official_language_server_does() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    assert_eq!(
        initialized["capabilities"]["linkedEditingRangeProvider"],
        true
    );
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let linked = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "textDocument/linkedEditingRange",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "position": { "line": line, "character": character } }),
        )
    };
    // The paragraph's two names, from either tag, as svelte-language-server 0.18.6 gives them.
    let names = json!([
        { "start": { "line": 7, "character": 1 }, "end": { "line": 7, "character": 2 } },
        { "start": { "line": 9, "character": 2 }, "end": { "line": 9, "character": 3 } },
    ]);
    for (line, character) in [(7, 1), (9, 3)] {
        let found = linked(&mut client, line, character);
        assert_eq!(found["ranges"], names);
        assert!(found["wordPattern"].is_string());
    }
    // Inside the element but outside its names.
    assert_eq!(linked(&mut client, 8, 1), json!(null));
    client.exit();
}

#[test]
fn a_component_closes_a_tag_as_the_official_language_server_does() {
    let text = "<div>\n\t<p>{a > 1}</\n</div>\n";
    let root = Scratch::new(&[("src/App.svelte", text)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let app = root.join("src/App.svelte");
    client.open(&app, text);
    let closed = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "html/tag",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "position": { "line": line, "character": character } }),
        )
    };
    // What svelte-language-server 0.18.6 writes after the `>` of `<div>` and the `</` of `<p>`.
    assert_eq!(closed(&mut client, 0, 5), json!("$0</div>"));
    assert_eq!(closed(&mut client, 1, 13), json!("p>"));
    // A `>` inside an expression closes nothing.
    assert_eq!(closed(&mut client, 1, 7), json!(null));
    client.exit();
}

#[test]
fn a_rename_rewrites_the_module_names_in_components_as_written() {
    let app = "<script lang=\"ts\">\n\timport Button from './lib/Button.svelte';\n\
               \timport { double } from './math';\n</script>\n";
    let button = "<script lang=\"ts\">\n\timport { double } from '../math.js';\n</script>\n";
    let root = Scratch::new(&[
        ("src/App.svelte", app),
        ("src/lib/Button.svelte", button),
        (
            "src/math.ts",
            "export const double = (n: number) => n * 2;\n",
        ),
    ]);
    let (mut client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    let renames = &initialized["capabilities"]["workspace"]["fileOperations"]["willRename"];
    assert_eq!(renames["filters"][0]["pattern"]["glob"], "**/*");
    // The editor's text of an open component, which it has not saved.
    let app_path = root.join("src/App.svelte");
    let edited = app.replace("</script>", "\timport again from './math.js';\n</script>");
    client.open(&app_path, &edited);
    let rename = |client: &mut Client, from: &str, to: &str| {
        let files = json!([{ "oldUri": uri(&root.join(from)), "newUri": uri(&root.join(to)) }]);
        client.request("workspace/willRenameFiles", &json!({ "files": files }))
    };
    let at = |line: u32, start: u32, end: u32| {
        json!({ "start": { "line": line, "character": start },
                "end": { "line": line, "character": end } })
    };
    let moved = rename(&mut client, "src/math.ts", "src/util/sums.ts");
    assert_eq!(
        moved["changes"][uri(&app_path)],
        json!([
            { "range": at(2, 25, 31), "newText": "./util/sums" },
            { "range": at(3, 20, 29), "newText": "./util/sums.js" },
        ]),
    );
    assert_eq!(
        moved["changes"][uri(&root.join("src/lib/Button.svelte"))],
        json!([{ "range": at(1, 25, 35), "newText": "../util/sums.js" }]),
    );
    // A moved component's own names change only where its folder does.
    let folder = rename(&mut client, "src/lib", "src/parts/lib");
    assert_eq!(
        folder["changes"][uri(&app_path)],
        json!([{ "range": at(1, 21, 40), "newText": "./parts/lib/Button.svelte" }]),
    );
    assert_eq!(
        folder["changes"][uri(&root.join("src/lib/Button.svelte"))],
        json!([{ "range": at(1, 25, 35), "newText": "../../math.js" }]),
    );
    client.exit();
}

#[test]
fn an_open_component_shows_the_code_it_compiles_to() {
    let saved = "<p>saved</p>\n";
    let root = Scratch::new(&[("src/Counter.svelte", saved), ("src/Other.svelte", saved)]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let counter = root.join("src/Counter.svelte");
    let unsaved = "<script>\n\tlet count = $state(0);\n</script>\n\n\
                   <button onclick={() => count++}>{count}</button>\n\n\
                   <style>\n\tbutton { color: red; }\n</style>\n";
    client.open(&counter, unsaved);
    let compiled = client.request("$/getCompiledCode", &json!(uri(&counter)));
    let javascript = compiled["js"]["code"].as_str().unwrap_or_default();
    // The client's code of the unsaved text, named after the file.
    assert!(
        javascript.contains("from \"svelte/internal/client\""),
        "{javascript}"
    );
    assert!(
        javascript.contains("export default function Counter("),
        "{javascript}"
    );
    assert!(javascript.contains("$.state(0)"), "{javascript}");
    assert!(compiled["js"]["map"]["mappings"].is_string(), "{compiled}");
    let stylesheet = compiled["css"]["code"].as_str().unwrap_or_default();
    assert!(stylesheet.contains("button.svelte-"), "{stylesheet}");
    assert_eq!(compiled["css"]["map"]["sources"], json!(["Counter.svelte"]));
    // VS Code's client sends the URI in an array.
    let listed = client.request("$/getCompiledCode", &json!([uri(&counter)]));
    assert_eq!(listed, compiled);
    // A component the editor has not opened has no code to show.
    let other = root.join("src/Other.svelte");
    assert_eq!(
        client.request("$/getCompiledCode", &json!(uri(&other))),
        json!(null)
    );
    client.exit();
}

#[test]
fn a_file_lists_the_module_names_that_import_it() {
    let app = "<script lang=\"ts\">\n\timport Button from './lib/Button.svelte';\n\
               \timport { double } from './math';\n</script>\n";
    let aliased = "<script>\n\timport Button from '$lib/Button.svelte';\n</script>\n";
    // As SvelteKit writes it: the paths apply to the files it includes, components too.
    let tsconfig = r#"{ "compilerOptions": { "paths": { "$lib/*": ["./src/lib/*"] } },
                        "include": ["src/**/*.ts", "src/**/*.js", "src/**/*.svelte"] }"#;
    let root = Scratch::new(&[
        ("tsconfig.json", tsconfig),
        ("src/App.svelte", app),
        ("src/Aliased.svelte", aliased),
        ("src/lib/Button.svelte", "<button>x</button>\n"),
        ("src/main.ts", "import Button from './lib/Button.svelte';\n"),
        (
            "src/lazy.js",
            "export const load = () => import('./lib/Button.svelte');\n",
        ),
        (
            "src/math.ts",
            "export const double = (n: number) => n * 2;\n",
        ),
        ("src/alias.ts", "import Button from '$lib/Button.svelte';\n"),
    ]);
    let (mut client, _) = Client::start_with(&root, false, &["--no-typescript"]);
    let button = root.join("src/lib/Button.svelte");
    let references = client.request("$/getFileReferences", &json!(uri(&button)));
    // VS Code's client sends the URI in an array.
    let listed = client.request("$/getFileReferences", &json!([uri(&button)]));
    assert_eq!(listed, references);
    let found: Vec<(String, u64, u64)> = (references.as_array().into_iter().flatten())
        .map(|reference| {
            let file = reference["uri"].as_str().unwrap_or_default();
            let file = file.rsplit('/').next().unwrap_or_default().to_owned();
            let start = &reference["range"]["start"];
            let line = start["line"].as_u64().unwrap_or_default();
            (file, line, start["character"].as_u64().unwrap_or_default())
        })
        .collect();
    let at = |file: &str, line, character| (file.to_owned(), line, character);
    assert_eq!(
        found,
        [
            at("Aliased.svelte", 1, 21),
            at("App.svelte", 1, 21),
            at("alias.ts", 0, 20),
            at("lazy.js", 0, 34),
            at("main.ts", 0, 20),
        ]
    );
    client.exit();
}
