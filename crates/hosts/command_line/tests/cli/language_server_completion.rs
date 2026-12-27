//! What the checker completes in the markup of a component.

use serde_json::json;

use crate::language_server::{Client, uri};
use crate::language_server_typescript::project;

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
    let (mut client, _) = Client::start(&root, false);
    let script = "<script lang=\"ts\">\n  const item = { alpha: 1 };\n</script>\n";
    for (index, (markup, label)) in [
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
    ]
    .into_iter()
    .enumerate()
    {
        let file = root.join(format!("src/Half{index}.svelte"));
        let text = format!("{script}{}\n", markup.replace('^', ""));
        std::fs::write(&file, &text).expect("write the component");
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
