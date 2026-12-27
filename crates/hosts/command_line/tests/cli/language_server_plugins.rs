//! The official Svelte extension's `svelte.plugin` settings in `rsvelte lsp`: each switch turns
//! its feature off, and on again without a restart.

use std::path::Path;

use serde_json::{Value, json};

use crate::language_server::{Client, uri};
use crate::language_server_typecheck::{project, published};
use crate::{Scratch, language_server_typescript};

const APP: &str = concat!(
    "<script>\n\tlet a = 1;\n</script>\n\n<p>\n\t{a}\n</p>\n\n",
    "<style>\n\tp {\n\t\tcolor: red;\n\t}\n</style>\n",
);

/// An editor of `root` that answers the server with `plugin` as its settings.
fn editor(root: &Path, plugin: &Value) -> Client {
    let (mut client, _) = Client::configured(root, json!({ "svelte.plugin": plugin }));
    client.asked_for("svelte.plugin");
    client
}

/// Changes the settings as VS Code tells a server that registered for them, without their values.
fn change(client: &mut Client, plugin: &Value) {
    client.settings = json!({ "svelte.plugin": plugin });
    reread(client);
}

/// Has the server ask for the settings again, all of them in one request.
fn reread(client: &mut Client) {
    client.notify(
        "workspace/didChangeConfiguration",
        &json!({ "settings": null }),
    );
    client.asked_for("svelte.plugin");
}

/// What `method` answers on the component, at `line` and `character` where it takes a position.
fn ask(client: &mut Client, file: &Path, method: &str, (line, character): (u32, u32)) -> Value {
    let position = json!({ "line": line, "character": character });
    let mut parameters = json!({ "textDocument": { "uri": uri(file) } });
    match method {
        "textDocument/selectionRange" => parameters["positions"] = json!([position]),
        "textDocument/colorPresentation" => {
            parameters["color"] = json!({ "red": 1, "green": 0, "blue": 0, "alpha": 1 });
            parameters["range"] = json!({ "start": position, "end": position });
        }
        _ => parameters["position"] = position,
    }
    client.request(method, &parameters)
}

/// Whether an answer has something to show.
fn shows(answer: &Value) -> bool {
    match answer {
        Value::Null => false,
        Value::Array(items) => !items.is_empty(),
        Value::Object(list) => list
            .get("items")
            .is_none_or(|items| items.as_array().is_some_and(|items| !items.is_empty())),
        _ => true,
    }
}

#[test]
fn each_switch_turns_its_feature_off_and_on_again() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let file = root.join("src/App.svelte");
    let mut client = editor(&root, &json!({}));
    client.open(&file, APP);
    for (part, feature, method, at) in [
        ("html", "hover", "textDocument/hover", (4, 1)),
        ("html", "completions", "textDocument/completion", (4, 1)),
        (
            "html",
            "linkedEditing",
            "textDocument/linkedEditingRange",
            (4, 2),
        ),
        ("html", "tagComplete", "html/tag", (4, 3)),
        ("css", "hover", "textDocument/hover", (10, 3)),
        ("css", "completions", "textDocument/completion", (10, 9)),
        (
            "css",
            "documentColors",
            "textDocument/documentColor",
            (0, 0),
        ),
        (
            "css",
            "colorPresentations",
            "textDocument/colorPresentation",
            (10, 9),
        ),
        (
            "css",
            "selectionRange",
            "textDocument/selectionRange",
            (10, 9),
        ),
        ("svelte", "hover", "textDocument/hover", (5, 3)),
        ("svelte", "completions", "textDocument/completion", (5, 3)),
        (
            "svelte",
            "selectionRange",
            "textDocument/selectionRange",
            (4, 1),
        ),
        (
            "svelte",
            "documentHighlight",
            "textDocument/documentHighlight",
            (9, 1),
        ),
    ] {
        // An end tag to write needs an element without one.
        let text = match (part, feature) {
            (_, "tagComplete") => APP.replace("</p>\n", "\n"),
            ("svelte", "hover" | "completions") => APP.replace("{a}", "{#if a}{/if}"),
            _ => APP.to_owned(),
        };
        client.notify(
            "textDocument/didChange",
            &json!({ "textDocument": { "uri": uri(&file), "version": 2 },
                     "contentChanges": [{ "text": text }] }),
        );
        change(&mut client, &json!({}));
        let on = ask(&mut client, &file, method, at);
        assert!(shows(&on), "{part}.{feature} is on: {on}");
        let mut settings = json!({});
        settings[part][feature] = json!({ "enable": false });
        change(&mut client, &settings);
        let off = ask(&mut client, &file, method, at);
        assert!(!shows(&off), "{part}.{feature} is off: {off}");
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_outline_lists_only_the_parts_that_are_on() {
    let root = Scratch::new(&[("src/App.svelte", APP)]);
    let file = root.join("src/App.svelte");
    let mut client = editor(&root, &json!({ "html": { "enable": false } }));
    client.open(&file, APP);
    let names = |client: &mut Client| -> Vec<Value> {
        let listed = ask(client, &file, "textDocument/documentSymbol", (0, 0));
        (listed.as_array().into_iter().flatten())
            .map(|symbol| symbol["kind"].clone())
            .collect()
    };
    // A rule is a class, and an element a field.
    assert_eq!(names(&mut client), [json!(5)]);
    change(
        &mut client,
        &json!({ "css": { "documentSymbols": { "enable": false } } }),
    );
    let elements = names(&mut client);
    assert!(!elements.is_empty() && elements.iter().all(|kind| *kind == json!(8)));
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_component_formats_only_while_the_format_is_on() {
    let text = "<p   class=\"x\">a</p>\n";
    let root = Scratch::new(&[("src/App.svelte", text), ("src/a.ts", "let   a=1\n")]);
    let mut client = editor(
        &root,
        &json!({ "svelte": { "format": { "enable": false } } }),
    );
    let format = |client: &mut Client, file: &str, text: &str| {
        let file = root.join(file);
        client.open(&file, text);
        let options = json!({ "tabSize": 2, "insertSpaces": true });
        client.request(
            "textDocument/formatting",
            &json!({ "textDocument": { "uri": uri(&file) }, "options": options }),
        )
    };
    assert!(!shows(&format(&mut client, "src/App.svelte", text)));
    // The switch is the Svelte part's.
    assert!(shows(&format(&mut client, "src/a.ts", "let   a=1\n")));
    change(&mut client, &json!({}));
    assert!(shows(&format(&mut client, "src/App.svelte", text)));
    assert_eq!(client.exit(), Some(0));
}

/// A component with a type error, a compiler warning and a style sheet's warning.
const WRONG: &str = "<script lang=\"ts\">\n\tconst n: number = 'x';\n</script>\n\
                     <img src=\"{n}\">\n<style>\n\timg { colr: red; }\n</style>\n";

#[test]
fn the_problems_of_a_part_that_is_off_are_not_shown() {
    let root = project(WRONG);
    let app = uri(&root.join("src/App.svelte"));
    let other = uri(&root.join("src/wrong.ts"));
    let codes = |diagnostics: &[Value]| -> Vec<String> {
        (diagnostics.iter())
            .filter(|d| d["source"] != "oxc")
            .map(|d| d["code"].to_string().replace('"', ""))
            .collect()
    };
    let mut client = editor(&root, &json!({}));
    client.open(&root.join("src/App.svelte"), WRONG);
    let has = |codes: &[String], code: &str| codes.iter().any(|c| c == code);
    let all = published(&mut client, &app, |d| has(&codes(d), "2322"));
    let shown = codes(&all);
    assert!(has(&shown, "a11y_missing_attribute"), "{shown:?}");
    assert!(has(&shown, "unknownProperties"), "{shown:?}");
    // TypeScript's codes are numbers, and the compiler's have words joined by `_`.
    let part_of = |code: &str| match code {
        code if code.parse::<u32>().is_ok() => "typescript",
        code if code.contains('_') => "svelte",
        _ => "css",
    };
    for part in ["typescript", "svelte", "css"] {
        let mut settings = json!({});
        settings[part]["diagnostics"] = json!({ "enable": false });
        change(&mut client, &settings);
        let left = published(&mut client, &app, |d| {
            codes(d).iter().all(|code| part_of(code) != part)
        });
        let others: Vec<_> = (shown.iter())
            .filter(|&code| part_of(code) != part)
            .cloned()
            .collect();
        assert_eq!(codes(&left), others);
        change(&mut client, &json!({}));
        published(&mut client, &app, |d| codes(d) == shown);
    }
    // The switches are a component's, so a script keeps its errors.
    change(&mut client, &json!({ "typescript": { "enable": false } }));
    published(&mut client, &app, |d| !has(&codes(d), "2322"));
    published(&mut client, &other, |d| has(&codes(d), "2322"));
    let level =
        |level| json!({ "svelte": { "compilerWarnings": { "a11y_missing_attribute": level } } });
    change(&mut client, &level("error"));
    let severe = published(&mut client, &app, |d| {
        (d.iter()).any(|d| d["code"] == "a11y_missing_attribute" && d["severity"] == 1)
    });
    assert_eq!(codes(&severe).len(), shown.len());
    change(&mut client, &level("ignore"));
    published(&mut client, &app, |d| {
        !has(&codes(d), "a11y_missing_attribute")
    });
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_checker_answers_only_what_its_switches_leave_on() {
    let text = "<script lang=\"ts\">\n\tconst n: number = 1;\n</script>\n{n}\n";
    let root = language_server_typescript::project();
    let file = root.join("src/App.svelte");
    let mut client = editor(&root, &json!({}));
    client.open(&file, text);
    assert!(shows(&ask(
        &mut client,
        &file,
        "textDocument/hover",
        (3, 1)
    )));
    change(
        &mut client,
        &json!({ "typescript": { "hover": { "enable": false } } }),
    );
    assert!(!shows(&ask(
        &mut client,
        &file,
        "textDocument/hover",
        (3, 1)
    )));
    assert!(shows(&ask(
        &mut client,
        &file,
        "textDocument/definition",
        (3, 1)
    )));
    change(&mut client, &json!({ "typescript": { "enable": false } }));
    assert!(!shows(&ask(
        &mut client,
        &file,
        "textDocument/definition",
        (3, 1)
    )));
    assert_eq!(client.exit(), Some(0));
}

/// What the client is offered at the end of the first line of the component `text`, after `trigger`
/// where one is given.
fn offered(client: &mut Client, file: &Path, text: &str, trigger: Option<&str>) -> Value {
    client.notify(
        "textDocument/didChange",
        &json!({ "textDocument": { "uri": uri(file), "version": 2 },
                 "contentChanges": [{ "text": text }] }),
    );
    let character = text.lines().next().map_or(0, str::len);
    let context = trigger.map_or_else(
        || json!({ "triggerKind": 1 }),
        |trigger| json!({ "triggerKind": 2, "triggerCharacter": trigger }),
    );
    client.request(
        "textDocument/completion",
        &json!({ "textDocument": { "uri": uri(file) }, "context": context,
                 "position": { "line": 0, "character": character } }),
    )
}

/// The abbreviations of `list`, each with the text it writes.
fn expansions(list: &Value) -> Vec<(&str, &str)> {
    (list["items"].as_array().into_iter().flatten())
        .filter(|item| item["detail"] == "Emmet Abbreviation")
        .filter_map(|item| {
            Some((
                item["label"].as_str()?,
                item["textEdit"]["newText"].as_str()?,
            ))
        })
        .collect()
}

#[test]
fn abbreviations_expand_in_the_markup_as_the_editor_sets_emmet() {
    let root = Scratch::new(&[("src/App.svelte", "")]);
    let file = root.join("src/App.svelte");
    let mut client = editor(&root, &json!({}));
    client.open(&file, "");
    let list = offered(&mut client, &file, "{a.b}", None);
    assert_eq!(expansions(&list), Vec::new());
    let list = offered(&mut client, &file, "ul>li*2", Some("*"));
    assert_eq!(
        expansions(&list),
        [("ul>li*2", "<ul>\n\t<li>${1}</li>\n\t<li>${0}</li>\n</ul>")]
    );
    // Each character typed gives another abbreviation, so the editor asks again.
    assert_eq!(list["isIncomplete"], json!(true));
    let list = offered(&mut client, &file, "{x}br", None);
    let range = &list["items"][0]["textEdit"]["range"];
    assert_eq!(
        range["start"]["character"], 3,
        "leaves the expression: {list}"
    );

    client.settings["emmet"] = json!({
        "showAbbreviationSuggestions": true,
        "showSuggestionsAsSnippets": true,
        "syntaxProfiles": { "html": "xhtml" },
        "extensionsPath": ["emmet"],
    });
    std::fs::create_dir_all(root.join("emmet")).expect("a directory");
    std::fs::write(
        root.join("emmet/snippets.json"),
        "{\n\t// ours\n\t\"html\": { \"snippets\": { \"brand\": \"b.brand\" } }\n}\n",
    )
    .expect("the user's snippets");
    reread(&mut client);
    let list = offered(&mut client, &file, "br", None);
    let found = expansions(&list);
    assert_eq!(found[0], ("br", "<br />"));
    assert!(
        found.contains(&("brand", "<b class=\"brand\">${0}</b>")),
        "{found:?}"
    );
    assert_eq!(list["items"][0]["kind"], json!(15));

    let off = json!({ "html": { "completions": { "emmet": false } } });
    client.settings["svelte.plugin"] = off;
    reread(&mut client);
    let list = offered(&mut client, &file, "br", None);
    assert_eq!(expansions(&list), Vec::new());
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn abbreviations_expand_in_a_style_sheet_that_does_not_parse_yet() {
    let root = Scratch::new(&[("src/App.svelte", "")]);
    let file = root.join("src/App.svelte");
    let mut client = editor(&root, &json!({}));
    client.open(&file, "");
    let labels = |list: &Value| -> Vec<String> {
        (list["items"].as_array().into_iter().flatten())
            .filter_map(|item| Some(item["label"].as_str()?.to_owned()))
            .collect()
    };
    let margin = [("margin: 10px;", "margin: 10px;")];
    let list = offered(&mut client, &file, "<style>p { m10\n}</style>", None);
    assert_eq!(expansions(&list), margin);
    assert_eq!(list["isIncomplete"], json!(true));
    let own = labels(&list);
    assert!(own.contains(&"color".to_owned()), "{list}");
    assert_eq!(own.last().map(String::as_str), Some("margin: 10px;"));
    // The sheet's own completions have no such trigger, and Emmet's abbreviations do.
    let list = offered(&mut client, &file, "<style>p { m10+\n}</style>", Some("+"));
    assert!(!labels(&list).contains(&"color".to_owned()), "{list}");

    let scss = "<style lang=\"scss\">p { m10\n}</style>";
    let list = offered(&mut client, &file, scss, None);
    assert_eq!(expansions(&list), margin);
    assert_eq!(labels(&list).len(), 1, "no completion but Emmet's in SCSS");

    client.settings["emmet"] = json!({ "excludeLanguages": ["scss"] });
    reread(&mut client);
    let list = offered(&mut client, &file, scss, None);
    assert_eq!(expansions(&list), Vec::new());

    let off = json!({ "css": { "completions": { "emmet": false } } });
    client.settings["svelte.plugin"] = off;
    reread(&mut client);
    let list = offered(&mut client, &file, "<style>p { m10\n}</style>", None);
    assert_eq!(expansions(&list), Vec::new());
    assert!(labels(&list).contains(&"color".to_owned()), "{list}");
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn the_custom_properties_of_the_global_style_sheets_complete() {
    let root = Scratch::new(&[
        ("src/App.svelte", ""),
        ("src/app.css", ":root { --one: 1px }\n"),
        ("src/theme/deep/dark.css", ":root { --two: 2px }\n"),
        ("src/other.css", ":root { --three: 3px }\n"),
    ]);
    let file = root.join("src/App.svelte");
    let files = "src/app.css, ./src/theme/**/*.css, src/missing.css";
    let mut client = editor(&root, &json!({ "css": { "globals": files } }));
    client.open(&file, "");
    let variables = |client: &mut Client| -> Vec<(Value, Value)> {
        let text = "<style>p { width: \n}</style>";
        let list = offered(client, &file, text, None);
        (list["items"].as_array().into_iter().flatten())
            .filter(|item| (item["label"].as_str()).is_some_and(|l| l.starts_with("var(--")))
            .map(|item| (item["label"].clone(), item["detail"].clone()))
            .collect()
    };
    let dark = (json!("var(--two)"), json!("src/theme/deep/dark.css"));
    assert_eq!(
        variables(&mut client),
        [(json!("var(--one)"), json!("src/app.css")), dark.clone()]
    );
    // A changed file is read again.
    std::fs::write(root.join("src/app.css"), ":root { --first: 1px }\n").expect("write");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    (std::fs::File::options()
        .write(true)
        .open(root.join("src/app.css")))
    .and_then(|file| file.set_modified(later))
    .expect("set the time");
    assert_eq!(
        variables(&mut client),
        [(json!("var(--first)"), json!("src/app.css")), dark]
    );
    change(&mut client, &json!({}));
    assert_eq!(variables(&mut client), []);
    assert_eq!(client.exit(), Some(0));
}
