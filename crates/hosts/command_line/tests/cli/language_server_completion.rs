//! What the checker completes in the markup of a component.

use serde_json::json;

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::language_server_typescript::project;

/// The component of `script` and `markup`, whose `^` is the cursor.
fn component(script: &str, markup: &str) -> String {
    format!("{script}{}\n", markup.replace('^', ""))
}

/// Writes each component of `markups` in `root`, named by `name` and its index, before the server
/// starts: the checker may answer nothing on a file it learns of as it is asked.
fn write_components<'m>(
    root: &Scratch,
    name: &str,
    script: &str,
    markups: impl Iterator<Item = &'m str>,
) {
    for (index, markup) in markups.enumerate() {
        let file = root.join(format!("src/{name}{index}.svelte"));
        std::fs::write(file, component(script, markup)).expect("write the component");
    }
}

#[test]
fn a_word_typed_in_the_markup_completes_with_its_import() {
    let root = project();
    std::fs::write(root.join("src/Button.svelte"), "<button>b</button>\n").expect("write");
    let script = "<script lang=\"ts\">\n  const x = 1;\n</script>\n";
    let cases = [
        ("<p>{doub^}</p>", "double", "./math"),
        ("<p title={doub^}>a</p>", "double", "./math"),
        ("{#if doub^}a{/if}", "double", "./math"),
        ("<Butt^ />", "Button", "./Button.svelte"),
    ];
    write_components(&root, "Typed", script, cases.iter().map(|case| case.0));
    let (mut client, _) = Client::start(&root, false);
    for (index, (markup, label, module)) in cases.into_iter().enumerate() {
        let file = root.join(format!("src/Typed{index}.svelte"));
        let text = component(script, markup);
        client.open(&file, &text);
        let end = markup.find('^').expect("a cursor") as u64;
        let list = client.request(
            "textDocument/completion",
            &json!({ "textDocument": { "uri": uri(&file) },
                     "position": { "line": 3, "character": end } }),
        );
        let item = (list["items"].as_array().into_iter().flatten())
            .find(|item| item["label"] == label && item["data"]["source"] == module)
            .unwrap_or_else(|| panic!("{markup}: {list}"));
        let import = item["additionalTextEdits"][0]["newText"].to_string();
        assert!(import.contains(module), "{markup}: {item}");
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn markup_that_does_not_parse_yet_completes() {
    let root = project();
    std::fs::write(root.join("src/Button.svelte"), "<button>b</button>\n").expect("write");
    let script = "<script lang=\"ts\">\n  const item = { alpha: 1 };\n</script>\n";
    let cases = [
        ("<p>{item.^}</p>", "alpha"),
        ("<p>{^}</p>", "item"),
        ("<p title={item.^}>a</p>", "alpha"),
        ("<p title={^}>a</p>", "item"),
        ("<p onclick={() => item.^}>a</p>", "alpha"),
        ("<Button label={^} />", "item"),
        ("<Button bind:label={^} />", "item"),
        ("{#if item.^}a{/if}", "alpha"),
        ("{#each ^ as x}a{/each}", "item"),
        ("{#each [item] as x}{x.^}{/each}", "alpha"),
        ("{@render item.^}", "alpha"),
        ("<Butt^", "Button"),
        ("<item.^", "alpha"),
        ("<div><p>{item.^}</div>", "alpha"),
    ];
    write_components(&root, "Half", script, cases.iter().map(|case| case.0));
    let (mut client, _) = Client::start(&root, false);
    for (index, (markup, label)) in cases.into_iter().enumerate() {
        let file = root.join(format!("src/Half{index}.svelte"));
        let text = component(script, markup);
        client.open(&file, &text);
        let cursor = markup.find('^').expect("a cursor") as u64;
        let list = client.request(
            "textDocument/completion",
            &json!({ "textDocument": { "uri": uri(&file) },
                     "position": { "line": 3, "character": cursor } }),
        );
        let found =
            (list["items"].as_array().into_iter().flatten()).any(|item| item["label"] == label);
        assert!(found, "{markup}: {list}");
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_components_props_complete_by_name_and_by_value() {
    let root = project();
    let props = concat!(
        "<script lang=\"ts\">\n",
        "  let { kind }: { kind: 'one' | 'two'; 'aria-label'?: string } = $props();\n",
        "</script>\n",
    );
    std::fs::write(root.join("src/Props.svelte"), props).expect("write");
    let script = "<script lang=\"ts\">\n  import Props from './Props.svelte';\n</script>\n";
    let cases = [
        ("<Props ^ />", &["kind", "aria-label?"][..]),
        ("<Props ^", &["kind", "aria-label?"]),
        ("<Props ki^ />", &["kind", "aria-label"]),
        ("<Props aria-l^></Props>", &["kind", "aria-label"]),
        ("<Props kind=\"one\" ^ />", &["aria-label?"]),
        ("<Props kind=\"^\" />", &["one", "two"]),
        ("<Props kind=\"o^\" />", &["one", "two"]),
    ];
    write_components(&root, "Uses", script, cases.iter().map(|case| case.0));
    let (mut client, _) = Client::start(&root, false);
    for (index, (markup, labels)) in cases.into_iter().enumerate() {
        let file = root.join(format!("src/Uses{index}.svelte"));
        let text = component(script, markup);
        client.open(&file, &text);
        let cursor = markup.find('^').expect("a cursor") as u64;
        let list = client.request(
            "textDocument/completion",
            &json!({ "textDocument": { "uri": uri(&file) },
                     "position": { "line": 3, "character": cursor } }),
        );
        let found: Vec<_> = (list["items"].as_array().into_iter().flatten())
            .filter_map(|item| item["label"].as_str())
            .collect();
        assert_eq!(found, labels, "{markup}: {list}");
        for item in list["items"].as_array().into_iter().flatten() {
            let typed = item["insertText"].as_str().unwrap_or("");
            assert!(!typed.contains(['"', '\'']), "{markup}: {item}");
        }
    }
    assert_eq!(client.exit(), Some(0));
}

#[test]
fn a_tag_completes_components_once_and_an_attribute_its_values_once() {
    let root = project();
    std::fs::write(root.join("src/Button.svelte"), "<button>b</button>\n").expect("write");
    let script = "<script lang=\"ts\">\n  import Button from './Button.svelte';\n</script>\n";
    let markups = ["<^", "<B^", "<button type=\"^\"></button>"];
    write_components(&root, "Once", script, markups.into_iter());
    let (mut client, _) = Client::start(&root, false);
    let mut complete = |index: usize, trigger: Option<&str>| {
        let markup = markups[index];
        let file = root.join(format!("src/Once{index}.svelte"));
        let text = component(script, markup);
        client.open(&file, &text);
        let cursor = markup.find('^').expect("a cursor") as u64;
        let context = trigger.map_or_else(
            || json!({ "triggerKind": 1 }),
            |trigger| json!({ "triggerKind": 2, "triggerCharacter": trigger }),
        );
        client.request(
            "textDocument/completion",
            &json!({ "textDocument": { "uri": uri(&file) }, "context": context,
                     "position": { "line": 3, "character": cursor } }),
        )
    };
    let labels = |list: &serde_json::Value| -> Vec<String> {
        (list["items"].as_array().into_iter().flatten())
            .filter_map(|item| Some(item["label"].as_str()?.to_owned()))
            .collect()
    };
    // The editor asks again once a name is typed, which then lists the component.
    let tag = complete(0, Some("<"));
    assert_eq!(tag["isIncomplete"], true);
    let named = complete(1, None);
    let buttons = labels(&named).iter().filter(|l| *l == "Button").count();
    assert_eq!(buttons, 1, "{named}");
    let values = complete(2, Some("\""));
    assert_eq!(labels(&values), ["button", "submit", "reset", "menu"]);
    assert_eq!(client.exit(), Some(0));
}
