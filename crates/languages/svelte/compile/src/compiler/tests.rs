use rsvelte_kernel::computation::pipeline::{RunOptions, Sharing, run};

use super::*;

const BUTTON: &str = "<button>Hi</button><style>button { color: red; }</style>";

/// The task's files for one target, run the way the command line runs them.
fn task_files(source: &str, target: Target) -> Vec<(String, String)> {
    let mut registry = Registry::new();
    crate::register(&mut registry);
    let document = Document::new("Button.svelte", source).expect("small");
    let identifier = match target {
        Target::Client => "svelte.compile/client",
        Target::Server => "svelte.compile/server",
    };
    let result = run(
        &registry,
        &[document],
        &RunOptions {
            tasks: &[identifier],
            sharing: Sharing::Shared,
            threads: Some(1),
        },
    )
    .expect("valid plugins")
    .remove(0);
    let (_, output) = result.outputs.into_iter().next().expect("one task ran");
    output
        .files
        .into_iter()
        .map(|f| (f.name.clone(), f.text))
        .collect()
}

#[test]
fn compile_gives_what_the_task_writes() {
    for generate in [Target::Client, Target::Server] {
        let options = CompileOptions {
            filename: "Button.svelte".to_owned(),
            generate,
            ..CompileOptions::default()
        };
        let result = compile(BUTTON, &options).expect("compiles");
        let mut files = vec![("js".to_owned(), result.js.code)];
        files.extend(
            result
                .css
                .map(|stylesheet| ("css".to_owned(), stylesheet.code)),
        );
        assert_eq!(files, task_files(BUTTON, generate), "{generate:?}");
        assert!(
            result.js.map.starts_with("{\"version\":3"),
            "{}",
            result.js.map
        );
    }
}

#[test]
fn the_source_map_names_the_source_by_its_file_name() {
    for filename in [
        "src/lib/Button.svelte",
        "C:\\app\\Button.svelte",
        "Button.svelte",
    ] {
        let options = CompileOptions {
            filename: filename.to_owned(),
            ..CompileOptions::default()
        };
        let map = compile(BUTTON, &options).expect("compiles").js.map;
        assert!(
            map.contains("\"sources\":[\"Button.svelte\"]"),
            "{filename}: {map}"
        );
    }
    let options = ModuleCompileOptions {
        filename: "src/lib/a.svelte.js".to_owned(),
        generate: Target::Client,
        dev: false,
        root_dir: None,
        experimental_async: false,
    };
    let map = compile_module("export const a = 1;\n", &options)
        .expect("compiles")
        .js
        .map;
    assert!(map.contains("\"sources\":[\"a.svelte.js\"]"), "{map}");
}

#[test]
fn a_warning_the_target_decides_is_the_targets_own() {
    let bound = r#"<script>let muted = $state(true);</script>
<video autoplay bind:muted><track kind="captions" /></video>"#;
    for (source, client, server) in [
        (bound, false, true),
        (r#"<audio autoplay muted=""></audio>"#, true, false),
        ("<audio autoplay></audio>", true, true),
    ] {
        for (generate, expected) in [(Target::Client, client), (Target::Server, server)] {
            let options = CompileOptions {
                generate,
                ..CompileOptions::default()
            };
            let warnings = compile(source, &options).expect("compiles").warnings;
            let codes: Vec<_> = warnings.iter().map(|w| &*w.code).collect();
            let expected: &[&str] = if expected { &["a11y_autoplay"] } else { &[] };
            assert_eq!(codes, expected, "{generate:?} {source}");
        }
    }
}

#[test]
fn compile_returns_the_warnings_the_task_reports() {
    let source = "<img src=\"a.png\">";
    let mut registry = Registry::new();
    crate::register(&mut registry);
    let document = Document::new("Image.svelte", source).expect("small");
    let reported = run(
        &registry,
        &[document],
        &RunOptions {
            tasks: &["svelte.compile/client"],
            sharing: Sharing::Shared,
            threads: Some(1),
        },
    )
    .expect("valid plugins")
    .remove(0)
    .outputs
    .remove(0)
    .1
    .diagnostics;
    let options = CompileOptions {
        filename: "Image.svelte".to_owned(),
        ..CompileOptions::default()
    };
    let warnings = compile(source, &options).expect("compiles").warnings;
    let codes: Vec<_> = warnings.iter().map(|w| &*w.code).collect();
    assert_eq!(codes, ["a11y_missing_attribute"]);
    assert_eq!(format!("{warnings:?}"), format!("{reported:?}"));
}

#[test]
fn the_filename_names_the_component_even_without_a_svelte_extension() {
    let named = |filename: &str| {
        let options = CompileOptions {
            filename: filename.to_owned(),
            ..CompileOptions::default()
        };
        compile("<p>hi</p>", &options).expect("compiles").js.code
    };
    assert!(named("Card.svelte").contains("function Card("));
    assert!(named("(unknown)").contains("function _unknown_("));
    assert!(named("/root/$foo.svelte").contains("function _$foo("));
}

#[test]
fn the_self_import_hint_names_the_component_or_self_without_a_filename() {
    let hint = |filename: &str| {
        let options = CompileOptions {
            filename: filename.to_owned(),
            ..CompileOptions::default()
        };
        let result = compile("{#if a}<svelte:self />{/if}", &options).expect("compiles");
        result.warnings[0].message.clone()
    };
    assert!(hint(UNKNOWN_FILENAME).contains("`import Self from './Self.svelte'`"));
    assert!(hint("/root/$foo.svelte").contains("`import _$foo from './$foo.svelte'`"));
}

#[test]
fn the_version_is_the_oracle_of_the_corpus() {
    let oracles = include_str!("../../../../../../corpus/_registry/oracles.json");
    let compile = oracles
        .split("\"svelte.compile\"")
        .nth(1)
        .expect("the corpus records svelte.compile");
    assert!(
        compile.contains(&format!("\"svelte\": \"{VERSION}\"")),
        "VERSION {VERSION} is not the corpus oracle"
    );
}

#[test]
fn compile_module_reads_javascript_whatever_the_name_says() {
    let compiled = |filename: &str, source: &str| {
        let options = ModuleCompileOptions {
            filename: filename.to_owned(),
            generate: Target::Client,
            dev: false,
            root_dir: None,
            experimental_async: false,
        };
        compile_module(source, &options)
    };
    let result = compiled("lib/a.svelte.js", "export const a = $state(1);\n").expect("compiles");
    // Upstream writes the banner above the module, on a line the map leaves unmapped.
    assert_eq!(
        result.js.code,
        format!(
            "/* a.svelte.js generated by Svelte v{VERSION} */\n\
             import * as $ from \"svelte/internal/client\";\nexport const a = 1;\n"
        )
    );
    assert!(
        result.js.map.starts_with("{\"version\":3") && result.js.map.contains("\"mappings\":\";"),
        "{}",
        result.js.map
    );
    compiled("a.svelte.ts", "let a: number = 1;\n").expect_err("a type is not JavaScript");
}

#[test]
fn a_module_file_store_subscription_is_the_module_error() {
    // Expected codes and offsets from svelte 5.57.3 `compileModule`.
    for generate in [Target::Client, Target::Server] {
        let compiled = |source: &str| {
            let options = ModuleCompileOptions {
                filename: "a.svelte.js".to_owned(),
                generate,
                dev: false,
                root_dir: None,
                experimental_async: false,
            };
            compile_module(source, &options)
        };
        let error = compiled("import { store } from 'somewhere';\n\nconsole.log($store);")
            .expect_err("a module has no component to subscribe in");
        assert_eq!(error.code, "store_invalid_subscription_module");
        assert_eq!(
            error.message,
            "Cannot reference store value outside a `.svelte` file\nhttps://svelte.dev/e/\
             store_invalid_subscription_module"
        );
        assert_eq!((error.span.start_offset, error.span.end_offset), (48, 54));
        // A rune is not a subscription, even when the module declares its name.
        compiled("let state = 1;\nexport const a = $state(state);\n").expect("compiles");
        // A `$name` the module does not declare is a global, as upstream's module loop leaves it.
        compiled("console.log($undeclared);\n").expect("compiles");
    }
}

#[test]
fn the_stylesheet_hash_comes_from_the_filename_or_else_from_the_stylesheet() {
    // svelte/compiler 5.57.3 gives these classes for this source.
    let source = "<p class=\"a\">x</p><style>.a { color: red; }</style>";
    let class = |filename: &str| {
        let options = CompileOptions {
            filename: filename.to_owned(),
            ..CompileOptions::default()
        };
        let stylesheet = compile(source, &options).expect("it compiles").css;
        stylesheet.expect("a stylesheet").code
    };
    assert!(class("Logo.svelte").contains("svelte-70rkpb"));
    assert!(class(UNKNOWN_FILENAME).contains("svelte-1erwqir"));
}

#[test]
fn a_filename_with_backslashes_compiles_as_the_same_filename_with_forward_slashes() {
    let source = "<p>a</p><svelte:head><title>t</title></svelte:head>\n\
                  <style>p { color: red }</style>\n";
    let output = |filename: &str, generate: Target, development: Development| {
        let options = CompileOptions {
            filename: filename.to_owned(),
            generate,
            development,
            ..CompileOptions::default()
        };
        let result = compile(source, &options).expect("it compiles");
        let stylesheet = result.css.expect("a stylesheet");
        (
            result.js.code,
            result.js.map,
            stylesheet.code,
            stylesheet.map,
        )
    };
    for (written, posix) in [
        ("C:\\a\\b\\App.svelte", "C:/a/b/App.svelte"),
        ("a\\b/c\\index.svelte", "a/b/c/index.svelte"),
    ] {
        for generate in [Target::Client, Target::Server] {
            for development in [Development::default(), Development::DEV] {
                let ours = output(written, generate, development);
                assert_eq!(ours, output(posix, generate, development), "{written}");
            }
        }
    }
    // svelte/compiler 5.63.0 gives this class for either spelling.
    let (_, _, stylesheet, _) =
        output("src\\lib\\A.svelte", Target::Client, Development::default());
    assert!(stylesheet.contains("svelte-xznt4m"), "{stylesheet}");
}

#[test]
fn the_component_is_named_after_the_file_as_written_and_hashed_below_the_root() {
    // svelte/compiler 5.63.0 names it `Foo`, after the folder `rootDir` drops.
    let source = "<p>a</p><style>p { color: red }</style>";
    let options = CompileOptions {
        filename: "/root/foo/index.svelte".to_owned(),
        root_dir: Some("/root/foo".to_owned()),
        development: Development::DEV,
        ..CompileOptions::default()
    };
    let result = compile(source, &options).expect("it compiles");
    assert!(
        result.js.code.contains("function Foo("),
        "{}",
        result.js.code
    );
    assert!(
        result
            .js
            .code
            .contains("Foo[$.FILENAME] = \"index.svelte\""),
        "{}",
        result.js.code
    );
    let stylesheet = result.css.expect("a stylesheet").code;
    assert!(stylesheet.contains("svelte-49zqbc"), "{stylesheet}");
}

#[test]
fn a_report_names_the_file_below_the_root_once_the_source_parses() {
    let options = |source: &str| {
        let options = CompileOptions {
            filename: "C:\\root\\App.svelte".to_owned(),
            root_dir: Some("C:\\root".to_owned()),
            ..CompileOptions::default()
        };
        crate::outcome(source, &options, None)
    };
    let warned = options(
        "<script>import { writable } from 'svelte/store'; const state = writable(0); \
         let a = $state(1);</script><img src=\"a.png\">{a}",
    );
    let expected = [
        r#""code":"store_rune_conflict","#,
        r#""filename":"C:/root/App.svelte","#,
        r#""code":"a11y_missing_attribute","#,
        r#""filename":"App.svelte","#,
    ];
    let mut rest = warned[2].as_str();
    for field in expected {
        let at = rest
            .find(field)
            .unwrap_or_else(|| panic!("{field} in {}", warned[2]));
        rest = &rest[at + field.len()..];
    }
    let [unparsed] = <[String; 1]>::try_from(options("<p>{</p>")).expect("an error");
    assert!(
        unparsed.contains(r#""filename":"C:/root/App.svelte""#),
        "{unparsed}"
    );
    assert!(unparsed.ends_with(r#","before":"runes"}"#), "{unparsed}");
    // svelte/compiler 5.63.0 names these as it does, before and after it drops the root.
    for (script, reported) in [
        ("let $a = 1;", r#""filename":"C:/root/App.svelte","#),
        ("console.log($$b);", r#""filename":"C:/root/App.svelte","#),
        ("$state(1);", r#""filename":"App.svelte","#),
    ] {
        let source = format!("<script>{script}</script>");
        let [report] = <[String; 1]>::try_from(options(&source)).expect("an error");
        assert!(report.contains(reported), "{report}");
    }
}

#[test]
fn an_injected_stylesheet_is_in_the_module_and_no_file() {
    let options = CompileOptions {
        filename: "Button.svelte".to_owned(),
        inject_stylesheet: injects_stylesheet(Some("injected")).expect("a value it takes"),
        ..CompileOptions::default()
    };
    let result = compile(BUTTON, &options).expect("it compiles");
    assert!(result.css.is_none());
    // Minified, as svelte/compiler 5.62.0 adds it.
    assert!(
        result.js.code.contains("button.svelte-") && result.js.code.contains("{color:red;}"),
        "{}",
        result.js.code
    );
    assert_eq!(injects_stylesheet(Some("external")), Ok(false));
    assert_eq!(
        injects_stylesheet(Some("none")),
        Err("`css` is \"external\" or \"injected\", not \"none\"".to_owned())
    );
}

/// Nested as deeply as the default stack of a thread does not hold.
const DEEP: usize = 1_000;

/// `f` on a thread with Rust's default stack, whatever `RUST_MIN_STACK` says.
fn on_a_small_stack(f: impl FnOnce() + Send + 'static) {
    on_a_stack_of(2 << 20, f);
}

fn on_a_stack_of(bytes: usize, f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(bytes)
        .spawn(f)
        .expect("a thread")
        .join()
        .expect("no panic");
}

#[test]
fn compile_has_stack_for_deep_markup() {
    on_a_small_stack(|| {
        let source = format!("{}{}", "<div>".repeat(DEEP), "</div>".repeat(DEEP));
        compile(&source, &CompileOptions::default()).expect("compiles");
    });
}

#[test]
fn compile_has_stack_to_drop_a_deep_selector() {
    on_a_stack_of(256 << 10, || {
        let depth = 2 * DEEP;
        let selector = format!("{}a{}", ":is(".repeat(depth), ")".repeat(depth));
        let style = format!("<p>x</p><style>{selector} {{ color: red }}</style>");
        // The second fails before it asks for the hash.
        for (script, strings) in [("", 6), ("<script>let $a;</script>", 1)] {
            let source = format!("{script}{style}");
            let options = CompileOptions::default();
            let ask: &AskHash<'_> = &|_, _| Ok("a".to_owned());
            assert_eq!(crate::outcome(&source, &options, None).len(), strings);
            assert_eq!(crate::outcome(&source, &options, Some(ask)).len(), strings);
        }
    });
}

#[test]
fn compile_module_has_stack_for_a_deep_expression() {
    on_a_small_stack(|| {
        let source = format!("export const a = {}{};", "[".repeat(DEEP), "]".repeat(DEEP));
        compile_module(&source, &ModuleCompileOptions::default()).expect("compiles");
    });
}

#[test]
fn a_compile_does_not_see_the_options_of_the_one_before() {
    let source = "<p>  a  <b>b</b></p><style>p { color: red; }</style>";
    let hash = Function::<CssHash>::new(|_| Ok("own-hash".to_owned()));
    let output = |preserve_whitespace, inject_stylesheet, stylesheet_hash| {
        let options = CompileOptions {
            filename: "App.svelte".to_owned(),
            preserve_whitespace,
            inject_stylesheet,
            css_hash: stylesheet_hash,
            ..CompileOptions::default()
        };
        let result = compile(source, &options).expect("compiles");
        (result.js.code, result.css.map(|stylesheet| stylesheet.code))
    };
    let mut first = Vec::new();
    for round in 0..2 {
        let mut outputs = Vec::new();
        for preserve_whitespace in [false, true] {
            for inject_stylesheet in [false, true] {
                for stylesheet_hash in [None, Some(hash.clone())] {
                    let own_hash = stylesheet_hash.is_some();
                    let (code, stylesheet) =
                        output(preserve_whitespace, inject_stylesheet, stylesheet_hash);
                    assert_eq!(code.contains("  a  "), preserve_whitespace, "{code}");
                    assert_eq!(stylesheet.is_none(), inject_stylesheet, "{code}");
                    assert_eq!(code.contains("own-hash"), own_hash, "{code}");
                    outputs.push((code, stylesheet));
                }
            }
        }
        if round == 0 {
            first = outputs;
        } else {
            assert_eq!(outputs, first);
        }
    }
}

// Svelte escapes each `*/` of an unused rule, including one in a `url(` argument.
#[test]
fn an_unused_rule_escapes_a_comment_closer_in_a_url_argument() {
    let source =
        "<p></p><style>b { background: url(\"/*x*/a\") url( /*y*/ c ) url(/*z*/d); }</style>";
    let result = compile(source, &CompileOptions::default()).expect("it compiles");
    let stylesheet = result.css.expect("a stylesheet").code;
    assert_eq!(
        stylesheet,
        "/* (unused) b { background: url(\"/*x*\\/a\") url( /*y*\\/ c ) url(/*z*\\/d); }*/"
    );
}

#[test]
fn a_stylesheet_hash_function_gets_the_name_before_it_becomes_an_identifier() {
    let named = |filename: &str| {
        let seen = Arc::new(std::sync::Mutex::new(String::new()));
        let sink = Arc::clone(&seen);
        let options = CompileOptions {
            filename: filename.to_owned(),
            css_hash: Some(Function::<CssHash>::new(move |input| {
                input.name.clone_into(&mut sink.lock().expect("unpoisoned"));
                Ok("own-hash".to_owned())
            })),
            ..CompileOptions::default()
        };
        let code = compile(BUTTON, &options).expect("compiles").js.code;
        let name = seen.lock().expect("unpoisoned").clone();
        (name, code)
    };
    // svelte/compiler 5.63.0 gives these names to `cssHash` and these to the component.
    for (filename, label, identifier) in [
        ("Button-group.svelte", "Button-group", "Button_group"),
        ("button-group/index.svelte", "Button-group", "Button_group"),
        ("foo.bar.svelte", "Foo.bar", "Foo_bar"),
        ("1-test.svelte", "1-test", "__test"),
        ("$foo.svelte", "$foo", "_$foo"),
        ("😀x.svelte", "😀x", "__x"),
        (UNKNOWN_FILENAME, "(unknown)", "_unknown_"),
    ] {
        let (name, code) = named(filename);
        assert_eq!(name, label, "{filename}");
        assert!(
            code.contains(&format!("function {identifier}(")),
            "{filename}\n{code}"
        );
    }
}

#[test]
fn the_custom_element_option_registers_a_component_without_a_tag() {
    let code = |source: &str, custom_element| {
        let options = CompileOptions {
            filename: "App.svelte".to_owned(),
            custom_element,
            ..CompileOptions::default()
        };
        let result = compile(source, &options).expect("compiles");
        assert_eq!(result.css.is_none(), custom_element, "{source}");
        result.js.code
    };
    // The option holds for the compile that asks for it, whatever ran before.
    for custom_element in [true, false, true] {
        let code = code(BUTTON, custom_element);
        assert_eq!(
            code.contains("$.create_custom_element(App, {}, [], [], { mode: \"open\" })"),
            custom_element,
            "{code}"
        );
        assert!(!code.contains("customElements.define"), "{code}");
    }
}

#[test]
fn a_custom_element_mixes_slots_and_render_tags() {
    let source = "<script>let { a } = $props();</script><slot />{@render a()}";
    let options = |custom_element| CompileOptions {
        custom_element,
        ..CompileOptions::default()
    };
    let code = compile(source, &options(true)).expect("compiles").js.code;
    assert!(
        code.contains("$.slot(") && code.contains("$.snippet("),
        "{code}"
    );
    let error = compile(source, &options(false)).expect_err("svelte rejects it");
    assert_eq!(error.code, "slot_snippet_conflict");
}
