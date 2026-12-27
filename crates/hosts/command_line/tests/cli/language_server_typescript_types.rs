//! The types `rsvelte lsp` shows in a component, which need the declarations the type check adds
//! to the project.

use serde_json::json;

use crate::Scratch;
use crate::language_server::{Client, uri};
use crate::typecheck::typecheck_config;

const BUTTON: &str = "<script lang=\"ts\">\n\
                      \tlet { label }: { label: string } = $props();\n\
                      </script>\n\
                      \n\
                      <button>{label}</button>\n";

const APP: &str = "<script lang=\"ts\">\n\
                   \timport Button from './Button.svelte';\n\
                   \tconst items = [{ name: 'x' }];\n\
                   </script>\n\
                   \n\
                   {#each items as item}<Button label={item.name} />{/each}\n\
                   <button onclick={(event) => event.x}>x</button>\n";

#[test]
fn a_component_shows_the_types_of_its_blocks_events_and_components() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    // A project that lists its files keeps them.
    let tsconfig = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler",
"target":"esnext","strict":true,"skipLibCheck":true,"noEmit":true,"types":[]},
"files":["src/App.svelte","src/Button.svelte"]}"#;
    let root = Scratch::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", tsconfig),
        ("src/App.svelte", APP),
        ("src/Button.svelte", BUTTON),
        ("node_modules/.keep", ""),
    ]);
    let (mut client, _) = Client::start(&root, false);
    let app = root.join("src/App.svelte");
    client.open(&app, APP);
    let mut shown = |line: u64, character: u64| {
        let hover = client.request(
            "textDocument/hover",
            &json!({ "textDocument": { "uri": uri(&app) },
                     "position": { "line": line, "character": character } }),
        );
        hover["contents"].to_string()
    };
    for (line, character, expected) in [
        (5, 18, "name: string"),
        (5, 24, "Component<"),
        (5, 30, "label: string"),
        (6, 19, "MouseEvent"),
    ] {
        let hover = shown(line, character);
        assert!(hover.contains(expected), "{expected} in {hover}");
    }
    let definition = client.request(
        "textDocument/definition",
        &json!({ "textDocument": { "uri": uri(&app) }, "position": { "line": 5, "character": 24 } }),
    );
    let button = uri(&root.join("src/Button.svelte"));
    assert_eq!(definition[0]["uri"], button, "{definition}");
    assert_eq!(client.exit(), Some(0));
}
