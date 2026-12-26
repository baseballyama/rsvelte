//! `jsPlugins` of the lint configuration: oxlint's JS plugins, run by Node.js.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

use crate::Scratch;
use crate::language_server::{Client, uri};

/// Reports each `foo`, with what a plugin reads around it, and can rename it.
const PLUGIN: &str = "
import { writeSync } from 'node:fs';
export default {
	meta: { name: 'demo' },
	rules: {
		'no-foo': {
			meta: {
				fixable: 'code',
				schema: [{ type: 'object', properties: { to: { default: 'bar' } } }],
			},
			create(context) {
				const [options] = context.options;
				return {
					Identifier(node) {
						if (node.name !== 'foo') return;
						console.log('a plugin may log');
						const { scopes } = context.sourceCode.scopeManager;
						const types = scopes.map(({ type }) => type);
						context.report({
							node,
							message: `${options?.to} ${context.settings.demo} ${types}`,
							fix: (fixer) => fixer.replaceText(node, options.to),
						});
					},
				};
			},
		},
		throws: { create: () => { throw new Error('the rule failed'); } },
		exits: { create: () => ({ 'Identifier[name=exit]': () => process.exit(0) }) },
		'half-character': {
			create: (context) => ({
				'Identifier[name=half]': (node) => context.report({ node, message: '😀'[0] }),
			}),
		},
		writes: { create: () => { writeSync(1, 'written past the console'); return {}; } },
	},
};
";

const CONFIGURATION: &str = r#"{
	"jsPlugins": ["./plugin.js"],
	"categories": { "correctness": "off" },
	"settings": { "demo": "setting" },
	"rules": {
		"svelte/no-target-blank": ["error", { "allowReferrer": true }],
		"svelte/no-at-html-tags": "error",
		"demo/no-foo": ["error", {}]
	}
}"#;

/// `é` and the emoji take fewer places in JavaScript's strings than in the file.
const COMPONENT: &str = r#"<p>é 😀</p>

<script lang="ts">
	let é: string = '😀', foo = é;
	// oxlint-disable-next-line demo/no-foo
	foo;
</script>

{@html foo}
"#;

fn project(configuration: &str) -> Scratch {
    Scratch::new(&[
        ("package.json", r#"{ "type": "module" }"#),
        ("plugin.js", PLUGIN),
        (".oxlintrc.json", configuration),
        ("src/App.svelte", COMPONENT),
        ("src/a.js", "export const foo = 1;\n"),
    ])
}

fn lint(command: &mut Command) -> Output {
    command
        .args(["lint", "--format", "json", "src"])
        .output()
        .expect("run CLI")
}

/// Each diagnostic's file, code, message, line and column, in order.
fn diagnostics(output: &Output) -> Vec<Value> {
    let report: Value = serde_json::from_slice(&output.stdout).expect("the report is JSON");
    let mut found: Vec<Value> = (report["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter())
    .map(|found| {
        let span = &found["labels"][0]["span"];
        json!([
            found["filename"],
            found["code"],
            found["message"],
            span["line"],
            span["column"]
        ])
    })
    .collect();
    found.sort_by_key(ToString::to_string);
    found
}

#[test]
fn a_javascript_plugin_lints_modules_and_the_scripts_of_components() {
    let project = project(CONFIGURATION);
    let output = lint(&mut crate::rsvelte(&project));
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        diagnostics(&output),
        [
            json!([
                "src/App.svelte",
                "demo(no-foo)",
                "bar setting global,module",
                4,
                27
            ]),
            json!([
                "src/App.svelte",
                "svelte(no-at-html-tags)",
                "`{@html}` can lead to XSS attack.",
                9,
                1
            ]),
            json!([
                "src/a.js",
                "demo(no-foo)",
                "bar setting global,module",
                1,
                14
            ]),
        ],
    );
    let logged = String::from_utf8_lossy(&output.stderr);
    assert!(logged.contains("a plugin may log"), "{logged}");
}

#[test]
fn the_fix_of_a_javascript_plugin_is_written() {
    let project = project(CONFIGURATION);
    let output = crate::rsvelte(&project)
        .args(["lint", "--fix", "src"])
        .output()
        .expect("run CLI");
    assert_eq!(output.status.code(), Some(1), "`{{@html}}` is left");
    let read = |file: &str| std::fs::read_to_string(project.join(file)).expect("a linted file");
    assert_eq!(read("src/a.js"), "export const bar = 1;\n");
    assert_eq!(
        read("src/App.svelte"),
        COMPONENT.replacen("foo = é", "bar = é", 1)
    );
}

#[test]
fn a_javascript_plugin_that_does_not_load_fails_the_run() {
    for (plugins, message) in [
        (r#""./missing.js""#, "Cannot find module './missing.js'"),
        (r#""./broken.js""#, "the module failed"),
        // The Svelte rules are rsvelte's own.
        (
            r#"{ "name": "svelte", "specifier": "./plugin.js" }"#,
            "Plugin name 'svelte' is already registered. Use a different name or an alias",
        ),
    ] {
        let project = project(&format!(r#"{{ "jsPlugins": [{plugins}] }}"#));
        std::fs::write(
            project.join("broken.js"),
            "throw new Error('the module failed');",
        )
        .expect("test file");
        let output = lint(&mut crate::rsvelte(&project));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{stdout}");
        assert!(stdout.contains(message), "{stdout}");
    }
}

#[test]
fn a_failing_javascript_rule_fails_only_the_file_it_reads() {
    for (rule, text, message) in [
        ("throws", "", "the rule failed"),
        ("exits", "exit;", "ended without an answer"),
        (
            "half-character",
            "half;",
            "a value that oxlint does not take",
        ),
    ] {
        let mut configuration: Value = serde_json::from_str(CONFIGURATION).expect("JSON");
        let rules = json!({ format!("demo/{rule}"): "warn" });
        configuration["overrides"] = json!([{ "files": ["src/bad*.js"], "rules": rules }]);
        let project = project(&configuration.to_string());
        for file in ["src/bad1.js", "src/bad2.js"] {
            std::fs::write(project.join(file), text).expect("test file");
        }
        let output = lint(&mut crate::rsvelte(&project));
        assert_eq!(output.status.code(), Some(1));
        let found = diagnostics(&output);
        let count = |part: &str| {
            let has = |found: &&Value| found[2].as_str().is_some_and(|text| text.contains(part));
            found.iter().filter(has).count()
        };
        assert_eq!(count(message), 2, "{found:?}");
        assert_eq!(count("bar setting"), 2, "{found:?}");
    }
}

#[test]
fn a_write_to_the_standard_output_of_node_does_not_read_as_an_answer() {
    let project =
        project(&CONFIGURATION.replace("\"rules\": {", "\"rules\": { \"demo/writes\": \"error\","));
    let output = lint(&mut crate::rsvelte(&project));
    assert_eq!(diagnostics(&output).len(), 3);
    let written = String::from_utf8_lossy(&output.stderr);
    assert!(written.contains("written past the console"), "{written}");
}

#[test]
fn node_runs_only_for_javascript_plugins() {
    let without = |configuration| {
        let project = project(configuration);
        lint(crate::rsvelte(&project).env("PATH", project.join("no-programs")))
    };
    let output = without(r#"{ "rules": { "svelte/no-at-html-tags": "error" } }"#);
    assert!(
        diagnostics(&output)
            .iter()
            .any(|found| found[1] == "svelte(no-at-html-tags)")
    );
    let output = without(CONFIGURATION);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("JS plugins need `node`"), "{stdout}");
}

#[test]
fn the_language_server_runs_javascript_plugins_after_a_crash_and_a_new_configuration() {
    let configuration =
        CONFIGURATION.replace("\"rules\": {", "\"rules\": { \"demo/exits\": \"error\",");
    let project = project(&configuration);
    let (mut client, _) = Client::start_with(&project, true, &["--no-typescript"]);
    let file = project.join("src/a.js");
    client.open(&file, "export const foo = 1;\n");
    let crash = project.join("src/crash.js");
    client.open(&crash, "exit;\n");
    let diagnose = |client: &mut Client, file: &Path| {
        let document = json!({ "textDocument": { "uri": uri(file) } });
        client.request("textDocument/diagnostic", &document)
    };
    let shown = |client: &mut Client| {
        let report = diagnose(client, &file);
        report["items"][0]["message"].to_string()
    };
    let before = shown(&mut client);
    assert!(before.contains("bar setting global,module"), "{before}");
    diagnose(&mut client, &crash);
    assert_eq!(shown(&mut client), before);
    let changed = configuration.replace("\"setting\"", "\"changed\"");
    let configuration = project.join(".oxlintrc.json");
    std::fs::write(&configuration, changed).expect("test file");
    client.notify(
        "workspace/didChangeWatchedFiles",
        &json!({ "changes": [{ "uri": uri(&configuration), "type": 2 }] }),
    );
    let after = shown(&mut client);
    assert!(after.contains("bar changed global,module"), "{after}");
    assert_eq!(client.exit(), Some(0));
}
