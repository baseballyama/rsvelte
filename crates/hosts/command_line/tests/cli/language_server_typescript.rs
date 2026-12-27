//! TypeScript's features in components, which `rsvelte lsp` gets from the type checker that
//! `rsvelte typecheck` runs.

use std::path::Path;

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::typecheck::typecheck_config;

const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"strict":true,"skipLibCheck":true,"noEmit":true,"types":[]},"include":["src"]}"#;

const APP: &str = "<script lang=\"ts\">\n\
                   \timport { double } from './math';\n\
                   \tlet count: number = 1;\n\
                   \tconst twice = double(count);\n\
                   \tconst label = count.toFixed(1);\n\
                   </script>\n\
                   \n\
                   <p>{twice} {label}</p>\n";

/// A Svelte project that `rsvelte typecheck` checks with the test checker, and with the content
/// mapper a release installs, which projects the components the editor opens.
pub(crate) fn project() -> Scratch {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    Scratch::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", TSCONFIG),
        ("node_modules/.keep", ""),
        ("src/App.svelte", APP),
        (
            "src/math.ts",
            "export function double(n: number): number {\n\treturn n * 2;\n}\n",
        ),
        ("src/main.ts", "export const n: number = 1;\n"),
    ])
}

fn at(path: &Path, line: u64, character: u64) -> Value {
    json!({
        "textDocument": { "uri": uri(path) },
        "position": { "line": line, "character": character },
    })
}

#[test]
fn hover_definition_and_completion_in_a_component_come_from_the_checker() {
    let root = project();
    let (mut client, initialized) = Client::start(&root, false);
    let capabilities = &initialized["capabilities"];
    // Hover stays, as the Svelte server shows it over the markup.
    for capability in ["completionProvider", "definitionProvider"] {
        assert!(
            !capabilities[capability].is_null(),
            "{capability} in {capabilities}"
        );
    }
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let hover = client.request("textDocument/hover", &at(&app, 2, 6));
    let contents = hover["contents"].to_string();
    assert!(contents.contains("let count: number"), "{hover}");
    let definition = client.request("textDocument/definition", &at(&app, 3, 16));
    let math = uri(&root.join("src/math.ts"));
    let targets = definition.as_array().expect("locations");
    assert!(
        targets.iter().any(|target| target["uri"] == math),
        "{definition}"
    );
    let completion = client.request("textDocument/completion", &at(&app, 4, 21));
    let items = completion["items"].as_array().or(completion.as_array());
    let labels: Vec<&str> = (items.expect("items").iter())
        .filter_map(|item| item["label"].as_str())
        .collect();
    assert!(labels.contains(&"toFixed"), "{labels:?}");
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_file_that_is_no_component_gets_no_answer_from_the_checker() {
    let root = project();
    let (mut client, _) = Client::start(&root, false);
    let main = root.join("src/main.ts");
    client.open(&main, "export const n: number = 1;\n");
    assert_eq!(
        client.request("textDocument/hover", &at(&main, 0, 13)),
        Value::Null
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn without_typescript_the_editor_is_offered_none_of_its_features() {
    let root = project();
    let (client, initialized) = Client::start_with(&root, false, &["--no-typescript"]);
    let capabilities = &initialized["capabilities"];
    // Hover and completion stay, as the Svelte server answers them over the markup.
    assert!(
        capabilities["definitionProvider"].is_null(),
        "definitionProvider in {capabilities}"
    );
    // The checker would complete after a backquote; nothing in the markup does.
    let triggers = &capabilities["completionProvider"]["triggerCharacters"];
    assert!(
        (triggers.as_array()).is_some_and(|all| !all.is_empty() && !all.contains(&json!("`"))),
        "{triggers}"
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_component_gets_the_fixes_of_lint_and_typescript_together() {
    let app = "<script lang=\"ts\">\n\
               \timport { n } from './main';\n\
               </script>\n\
               \n\
               <p>{double(1)} {\"x\"}</p>\n";
    let root = project();
    std::fs::write(
        root.join(".oxlintrc.json"),
        r#"{ "rules": { "svelte/no-useless-mustaches": "error" } }"#,
    )
    .expect("write the lint configuration");
    let (mut client, initialized) = Client::start(&root, true);
    let kinds = &initialized["capabilities"]["codeActionProvider"]["codeActionKinds"];
    for kind in ["quickfix", "source.fixAll.oxc", "source.organizeImports.ts"] {
        assert!(
            kinds.as_array().is_some_and(|k| k.contains(&json!(kind))),
            "{kinds}"
        );
    }
    let file = root.join("src/App.svelte");
    client.open(&file, app);
    // The client asks for the diagnostics before it asks for their actions.
    client.request(
        "textDocument/diagnostic",
        &json!({ "textDocument": { "uri": uri(&file) } }),
    );
    let range = |sl: u64, sc: u64, el: u64, ec: u64| json!({ "start": { "line": sl, "character": sc }, "end": { "line": el, "character": ec } });
    // The type check's error, as the editor hands back the diagnostics it shows.
    let missing = json!({ "range": range(4, 4, 4, 10), "severity": 1, "code": 2304,
                          "source": "ts", "message": "Cannot find name 'double'." });
    let actions = client.request(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(&file) }, "range": range(4, 4, 4, 20),
                 "context": { "diagnostics": [missing], "only": ["quickfix"] } }),
    );
    let titles: Vec<&str> = (actions.as_array().expect("actions").iter())
        .filter_map(|action| action["title"].as_str())
        .collect();
    // A lint fix is the preferred action for its problem.
    let lint = (actions.as_array().expect("actions").iter()).any(|a| a["isPreferred"] == true);
    assert!(lint, "{titles:?}");
    let import = (actions.as_array().expect("actions").iter())
        .find(|action| action["title"] == "Add import from \"./math\"")
        .unwrap_or_else(|| panic!("{titles:?}"));
    // The import goes on the line after the one the script has.
    let edits = &import["edit"]["changes"][uri(&file)];
    assert_eq!(
        edits[0]["range"]["start"],
        json!({ "line": 2, "character": 0 }),
        "{edits}"
    );
    // Indented as the script's import before it.
    assert_eq!(
        edits[0]["newText"], "\timport { double } from './math';\n",
        "{edits}"
    );
    // Organizing the imports drops the unused one, where the component writes it.
    let organized = client.request(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(&file) }, "range": range(0, 0, 0, 0),
                 "context": { "diagnostics": [], "only": ["source.organizeImports"] } }),
    );
    assert_eq!(
        organized[0]["kind"], "source.organizeImports.ts",
        "{organized}"
    );
    let removed = &organized[0]["edit"]["changes"][uri(&file)][0]["range"];
    assert_eq!(
        removed["start"],
        json!({ "line": 1, "character": 1 }),
        "{organized}"
    );
    assert_eq!(client.exit(), Some(0));
}

/// The import that the fix of a missing `double` in `file` adds.
fn added_import(client: &mut Client, file: &Path) -> String {
    let range =
        json!({ "start": { "line": 3, "character": 4 }, "end": { "line": 3, "character": 10 } });
    let missing = json!({ "range": range, "severity": 1, "code": 2304,
                          "source": "ts", "message": "Cannot find name 'double'." });
    let actions = client.request(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(file) }, "range": range,
                 "context": { "diagnostics": [missing], "only": ["quickfix"] } }),
    );
    let import = (actions.as_array().expect("actions").iter())
        .find(|action| action["title"] == "Add import from \"./math\"")
        .unwrap_or_else(|| panic!("{actions}"));
    let edits = &import["edit"]["changes"][uri(file)];
    edits[0]["newText"]
        .as_str()
        .unwrap_or_else(|| panic!("{edits}"))
        .trim()
        .to_owned()
}

#[test]
fn the_checker_reads_the_editors_typescript_settings_and_their_changes() {
    let app = "<script lang=\"ts\">\n\
               </script>\n\
               \n\
               <p>{double(1)}</p>\n";
    let root = project();
    let settings = json!({ "typescript": { "preferences": { "quoteStyle": "double" } } });
    let (mut client, _) = Client::configured(&root, settings);
    let file = root.join("src/App.svelte");
    client.open(&file, app);
    assert_eq!(
        added_import(&mut client, &file),
        "import { double } from \"./math\";"
    );
    // The editor tells only that the settings changed, and answers what they are now.
    client.settings = json!({ "typescript": { "preferences": { "quoteStyle": "single" } } });
    client.notify(
        "workspace/didChangeConfiguration",
        &json!({ "settings": null }),
    );
    // The client answers that request while it waits, so the checker reads the change before the
    // next request; the component is still read through the content mapper.
    let hover = client.request("textDocument/hover", &at(&file, 3, 5));
    let markup = json!({ "line": 3, "character": 4 });
    assert_eq!(hover["range"]["start"], markup, "{hover}");
    assert_eq!(
        added_import(&mut client, &file),
        "import { double } from './math';"
    );
    assert_eq!(client.exit(), Some(0));
}

const HINTED: &str = "<script lang=\"ts\">\n\
                      \timport { double } from './math';\n\
                      \tconst twice = double(2);\n\
                      </script>\n\
                      \n\
                      {#each [1] as item}<p>{double(item)}</p>{/each}\n";

/// Each inlay hint in `file`, as its line, its character and its label.
fn hints(client: &mut Client, file: &Path) -> Vec<(u64, u64, String)> {
    let whole =
        json!({ "start": { "line": 0, "character": 0 }, "end": { "line": 6, "character": 0 } });
    let hints = client.request(
        "textDocument/inlayHint",
        &json!({ "textDocument": { "uri": uri(file) }, "range": whole }),
    );
    let label = |hint: &Value| match &hint["label"] {
        Value::Array(parts) => parts.iter().filter_map(|p| p["value"].as_str()).collect(),
        label => label.as_str().unwrap_or_default().to_owned(),
    };
    (hints.as_array().into_iter().flatten())
        .map(|hint| {
            let at = &hint["position"];
            let line = at["line"].as_u64().unwrap_or_else(|| panic!("{hint}"));
            (
                line,
                at["character"].as_u64().unwrap_or_default(),
                label(hint),
            )
        })
        .collect()
}

#[test]
fn inlay_hints_in_the_script_and_the_markup_come_from_the_checker() {
    let root = project();
    let settings = json!({ "typescript": { "inlayHints": {
        "parameterNames": { "enabled": "all" }, "variableTypes": { "enabled": true },
    } } });
    let (mut client, initialized) = Client::configured(&root, settings);
    assert_eq!(initialized["capabilities"]["inlayHintProvider"], true);
    let file = root.join("src/App.svelte");
    client.open(&file, HINTED);
    assert_eq!(
        hints(&mut client, &file),
        [
            (2, 12, ": number".to_owned()),
            (2, 22, "n:".to_owned()),
            (5, 30, "n:".to_owned()),
        ]
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_change_of_the_settings_asks_the_editor_for_the_hints_again() {
    let root = project();
    let (mut client, _) = Client::configured(&root, json!({}));
    let file = root.join("src/App.svelte");
    client.open(&file, HINTED);
    assert_eq!(hints(&mut client, &file), []);
    client.settings = json!({ "typescript": { "inlayHints": {
        "parameterNames": { "enabled": "literals" },
    } } });
    client.notify(
        "workspace/didChangeConfiguration",
        &json!({ "settings": null }),
    );
    client.requested("workspace/inlayHint/refresh");
    assert_eq!(hints(&mut client, &file), [(2, 22, "n:".to_owned())]);
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn names_in_the_script_and_the_markup_are_colored_by_the_checker() {
    let app = "<script lang=\"ts\">\n\
               \timport { double } from './math';\n\
               \tconst twice = double(2);\n\
               </script>\n\
               \n\
               {#each [1] as item}<p>{double(item)} {twice}</p>{/each}\n";
    let root = project();
    let (mut client, initialized) = Client::start(&root, false);
    let legend = &initialized["capabilities"]["semanticTokensProvider"]["legend"];
    let file = root.join("src/App.svelte");
    client.open(&file, app);
    let tokens = client.request(
        "textDocument/semanticTokens/full",
        &json!({ "textDocument": { "uri": uri(&file) } }),
    );
    let data: Vec<u64> = (tokens["data"].as_array().into_iter().flatten())
        .filter_map(Value::as_u64)
        .collect();
    // Each token is its line and its start, relative to the one before, its length and its kind.
    let (mut line, mut start) = (0, 0);
    let mut colored = Vec::new();
    for token in data.chunks(5) {
        if token[0] > 0 {
            start = 0;
        }
        line += token[0];
        start += token[1];
        let kind = legend["tokenTypes"][usize::try_from(token[3]).expect("an index")].clone();
        colored.push((line, start, token[2], kind));
    }
    assert_eq!(
        colored,
        [
            (2, 7, 5, json!("variable")),
            (2, 15, 6, json!("function")),
            (5, 14, 4, json!("variable")),
            (5, 23, 6, json!("function")),
            (5, 30, 4, json!("variable")),
            (5, 38, 5, json!("variable")),
        ]
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_calls_of_a_function_in_a_component_come_from_the_checker() {
    // Each call's function by its name and its file, and where it calls.
    type Call = (Value, Value, Vec<(Value, Value)>);
    let app = "<script lang=\"ts\">\n\
               \timport { double } from './math';\n\
               \tfunction quadruple(n: number) { return double(double(n)); }\n\
               \tfunction octuple(n: number) { return double(quadruple(n)); }\n\
               </script>\n\
               \n\
               <p>{octuple(1)}</p>\n";
    let root = project();
    let (mut client, initialized) = Client::start(&root, false);
    assert_eq!(initialized["capabilities"]["callHierarchyProvider"], true);
    let file = root.join("src/App.svelte");
    client.open(&file, app);
    let items = client.request("textDocument/prepareCallHierarchy", &at(&file, 2, 12));
    let quadruple = &items[0];
    assert_eq!(quadruple["name"], "quadruple", "{items}");
    let start = |range: &Value| {
        (
            range["start"]["line"].clone(),
            range["start"]["character"].clone(),
        )
    };
    let mut calls = |direction: &str, end: &str| -> Vec<Call> {
        let calls = client.request(
            &format!("callHierarchy/{direction}"),
            &json!({ "item": quadruple }),
        );
        (calls.as_array().into_iter().flatten())
            .map(|call| {
                let ranges = call["fromRanges"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(start)
                    .collect();
                (call[end]["name"].clone(), call[end]["uri"].clone(), ranges)
            })
            .collect()
    };
    let math = json!(uri(&root.join("src/math.ts")));
    let app = json!(uri(&file));
    let (line, two) = (json!(2), json!(3));
    assert_eq!(
        calls("outgoingCalls", "to"),
        [(
            json!("double"),
            math,
            vec![(line.clone(), json!(40)), (line, json!(47))]
        )]
    );
    assert_eq!(
        calls("incomingCalls", "from"),
        [(json!("octuple"), app, vec![(two, json!(45))])]
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_code_lens_counts_the_references_and_runs_the_editors_command() {
    let app = "<script lang=\"ts\">\n\
               \tfunction quadruple(n: number) { return n * 4; }\n\
               </script>\n\
               \n\
               <p>{quadruple(1)} {quadruple(2)}</p>\n";
    let root = project();
    let settings = json!({ "typescript": { "referencesCodeLens": {
        "enabled": true, "showOnAllFunctions": true,
    } } });
    let options = json!({ "codeLensShowLocationsCommandName": "editor.showLocations" });
    let (mut client, initialized) = Client::configured_with(&root, settings, &options);
    assert_eq!(
        initialized["capabilities"]["codeLensProvider"]["resolveProvider"],
        true
    );
    let file = root.join("src/App.svelte");
    client.open(&file, app);
    let lenses = client.request(
        "textDocument/codeLens",
        &json!({ "textDocument": { "uri": uri(&file) } }),
    );
    let lens = lenses.get(0).unwrap_or_else(|| panic!("{lenses}"));
    let start = json!({ "line": 1, "character": 10 });
    assert_eq!(lens["range"]["start"], start, "{lenses}");
    let resolved = client.request("codeLens/resolve", lens);
    let command = &resolved["command"];
    assert_eq!(command["title"], "2 references", "{resolved}");
    assert_eq!(command["command"], "editor.showLocations", "{resolved}");
    let places: Vec<&Value> = (command["arguments"][2].as_array().into_iter().flatten())
        .map(|place| &place["range"]["start"])
        .collect();
    assert_eq!(
        places,
        [
            &json!({ "line": 4, "character": 4 }),
            &json!({ "line": 4, "character": 19 }),
        ]
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_component_lists_its_imports_and_their_uses_but_no_end_tag() {
    let tsconfig = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"strict":true,"skipLibCheck":true,"noEmit":true,"types":[],"paths":{"$lib/*":["./src/lib/*"]}},
"include":["src/**/*.ts","src/**/*.svelte"]}"#;
    let app = "<script lang=\"ts\">\n\
               \timport Button from './lib/Button.svelte';\n\
               \timport { double } from './math';\n\
               </script>\n\
               \n\
               <Button />\n\
               <Button></Button>\n\
               {#if Button}<p>{double(1)}</p>{/if}\n";
    let aliased = "<script>\n\timport Button from '$lib/Button.svelte';\n</script>\n\n<Button />\n";
    let main = "import Button from './lib/Button.svelte';\nexport const b = Button;\n";
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let root = Scratch::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", tsconfig),
        ("node_modules/.keep", ""),
        ("src/App.svelte", app),
        ("src/Aliased.svelte", aliased),
        ("src/lib/Button.svelte", "<button>x</button>\n"),
        ("src/main.ts", main),
        (
            "src/math.ts",
            "export function double(n: number): number {\n\treturn n * 2;\n}\n",
        ),
    ]);
    let (mut client, _) = Client::start(&root, false);
    let file = root.join("src/App.svelte");
    client.open(&file, app);
    let button = root.join("src/lib/Button.svelte");
    let references = client.request("$/getComponentReferences", &json!(uri(&button)));
    let mut found: Vec<(String, u64, u64, u64)> = (references.as_array().into_iter().flatten())
        .map(|reference| {
            let file = reference["uri"].as_str().unwrap_or_default();
            let file = file.rsplit('/').next().unwrap_or_default().to_owned();
            let (start, end) = (&reference["range"]["start"], &reference["range"]["end"]);
            let number = |value: &Value| value.as_u64().unwrap_or_default();
            let line = number(&start["line"]);
            (
                file,
                line,
                number(&start["character"]),
                number(&end["character"]),
            )
        })
        .collect();
    found.sort();
    let at = |file: &str, line, start, end| (file.to_owned(), line, start, end);
    // As the official server answers, in the order of its files.
    assert_eq!(
        found,
        [
            at("Aliased.svelte", 1, 8, 14),
            at("Aliased.svelte", 4, 1, 7),
            at("App.svelte", 1, 8, 14),
            at("App.svelte", 5, 1, 7),
            at("App.svelte", 6, 1, 7),
            at("App.svelte", 7, 5, 11),
            at("main.ts", 0, 7, 13),
            at("main.ts", 1, 17, 23),
        ]
    );
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn an_added_import_is_indented_as_the_script() {
    let root = project();
    let (mut client, _) = Client::start(&root, false);
    let mut added = |name: &str, text: &str| {
        let file = root.join(format!("src/{name}.svelte"));
        std::fs::write(&file, text).expect("write the component");
        client.open(&file, text);
        let line = text
            .lines()
            .position(|l| l.contains("double("))
            .expect("a call");
        let character = text.lines().nth(line).and_then(|l| l.find("double"));
        let range = json!({ "start": { "line": line, "character": character },
                            "end": { "line": line, "character": character.map(|c| c + 6) } });
        let missing = json!({ "range": range, "severity": 1, "code": 2304,
                              "source": "ts", "message": "Cannot find name 'double'." });
        let actions = client.request(
            "textDocument/codeAction",
            &json!({ "textDocument": { "uri": uri(&file) }, "range": range,
                     "context": { "diagnostics": [missing], "only": ["quickfix"] } }),
        );
        let import = (actions.as_array().into_iter().flatten())
            .find(|action| action["title"] == "Add import from \"./math\"")
            .unwrap_or_else(|| panic!("{actions}"));
        import["edit"]["changes"][uri(&file)][0]["newText"].clone()
    };
    // The first import of a script, which the checker writes at the start of the line.
    let first = "<script lang=\"ts\">\n  const x = 1;\n</script>\n\n<p>{double(x)}</p>\n";
    assert_eq!(
        added("First", first),
        "\n  import { double } from \"./math\";\n"
    );
    // After another import, which the checker copies the indentation of.
    let next =
        "<script lang=\"ts\">\n\timport { n } from './main';\n</script>\n\n<p>{double(n)}</p>\n";
    assert_eq!(added("Next", next), "\timport { double } from './math';\n");
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_word_typed_in_the_markup_completes_with_its_import() {
    let root = project();
    std::fs::write(root.join("src/Button.svelte"), "<button>b</button>\n").expect("write");
    let (mut client, _) = Client::start(&root, false);
    let script = "<script lang=\"ts\">\n  const x = 1;\n</script>\n";
    for (index, (markup, label, module)) in [
        ("<p>{doub^}</p>", "double", "./math"),
        ("<p title={doub^}>a</p>", "double", "./math"),
        ("{#if doub^}a{/if}", "double", "./math"),
        ("<Butt^ />", "Button", "./Button.svelte"),
    ]
    .into_iter()
    .enumerate()
    {
        let file = root.join(format!("src/Typed{index}.svelte"));
        let text = format!("{script}{}\n", markup.replace('^', ""));
        std::fs::write(&file, &text).expect("write the component");
        client.open(&file, &text);
        let end = markup.find('^').expect("a cursor") as u64;
        let list = client.request("textDocument/completion", &at(&file, 3, end));
        let item = (list["items"].as_array().into_iter().flatten())
            .find(|item| item["label"] == label && item["data"]["source"] == module)
            .unwrap_or_else(|| panic!("{markup}: {list}"));
        let import = item["additionalTextEdits"][0]["newText"].to_string();
        assert!(import.contains(module), "{markup}: {item}");
    }
    assert_eq!(client.exit(), Some(0));
}
