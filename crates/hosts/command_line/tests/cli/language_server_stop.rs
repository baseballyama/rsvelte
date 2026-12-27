//! How `rsvelte lsp` stops when the type checker does not.

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::Client;
use crate::typecheck::typecheck_config;

/// A type checker that answers `initialize` and then nothing, as one that hangs does.
const HANGING: &str = r#"
if (!process.argv.includes('--lsp')) process.exit(1);
process.stdin.on('data', (data) => {
	const id = /"id":(\d+),"method":"initialize"/.exec(data)?.[1];
	if (!id) return;
	const body = `{"jsonrpc":"2.0","id":${id},"result":{"capabilities":{}}}`;
	process.stdout.write(`Content-Length: ${body.length}\r\n\r\n${body}`);
});
setInterval(() => {}, 1000);
"#;

#[test]
fn a_checker_that_hangs_does_not_keep_the_server_from_stopping() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let mut config: Value = serde_json::from_str(&config).expect("JSON");
    let root = Scratch::new(&[
        ("checker.mjs", HANGING),
        ("tsconfig.json", "{}"),
        ("node_modules/.keep", ""),
        ("src/App.svelte", ""),
    ]);
    config["plugins"]["typescript.check"]["command"] = json!(["node", root.join("checker.mjs")]);
    std::fs::write(root.join("rsvelte.config.json"), config.to_string()).expect("a configuration");
    let (mut client, _) = Client::start(&root, false);
    client.open(&root.join("src/App.svelte"), "");
    assert_eq!(client.exit(), Some(0));
}
