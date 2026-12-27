//! `rsvelte typecheck` of the Svelte compiler's own errors and warnings, which svelte-check
//! reports in a component before TypeScript's findings.

use crate::typecheck::Native;
use crate::typecheck_events::{check, check_with};

/// The compiler's first error of a component, or its warnings, in TypeScript and in JavaScript,
/// with the hint svelte-check adds to an error in a JavaScript script. svelte-check 4.7.8
/// reports these lines.
#[test]
fn typecheck_reports_the_compilers_errors_and_warnings() {
    let report = check(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"allowJs":true,"checkJs":true},
"include":["src"]}"#,
        ),
        (
            "src/Await.svelte",
            "<script lang=\"ts\">\n\tlet { n }: { n: number } = $props();\n\tawait 1;\n\
             </script>\n{n}\n",
        ),
        (
            "src/Arguments.svelte",
            "<script>\n\tlet x = $state(1, 2);\n</script>\n{x}\n",
        ),
        (
            "src/Brace.svelte",
            "<script>\n\tlet { n } = $props();\n\t}\n</script>\n{n}\n",
        ),
        (
            "src/Store.svelte",
            "<script lang=\"ts\">\n\timport type { w } from \"./s\";\n</script>\n\n{$w}\n",
        ),
        (
            "src/Placement.svelte",
            "<script>\n\tconst x = String($state(0));\n</script>\n{x}\n",
        ),
        (
            "src/Image.svelte",
            "<script lang=\"ts\">\n\tlet n = $state(1);\n</script>\n<img src=\"x.png\">\n",
        ),
        (
            "src/Style.svelte",
            "<p>a</p>\n<style>\n\t.unused { color: red; }\n</style>\n",
        ),
        (
            "src/Open.svelte",
            "<script lang=\"ts\">\n\tlet x: number = 1;\n</script>\n\n{#if x}\n",
        ),
        ("src/s.ts", "export type w = number;\n"),
    ]);
    assert_eq!(
        report,
        "src/Arguments.svelte(2,10): error rune_invalid_arguments_length: `$state` must be called \
         with zero or one arguments\nhttps://svelte.dev/e/rune_invalid_arguments_length\n\
         src/Arguments.svelte(2,20): error TS2554: Expected 0-1 arguments, but got 2.\n\
         src/Await.svelte(3,2): error experimental_async: Cannot use `await` in deriveds and \
         template expressions, or at the top level of a component, unless the \
         `experimental.async` compiler option is `true`\nhttps://svelte.dev/e/experimental_async\n\
         src/Brace.svelte(3,2): error js_parse_error: Unexpected token\n\
         https://svelte.dev/e/js_parse_error\n\nIf you expect this syntax to work, here are some \
         suggestions: \nIf you use typescript with `svelte-preprocess`, did you add \
         `lang=\"ts\"` to your `script` tag? \nDid you setup a `svelte.config.js` or \
         `vite.config.js`? \nSee \
         https://github.com/sveltejs/language-tools/tree/master/docs#using-with-preprocessors \
         for more info.\n\
         src/Brace.svelte(5,2): error TS2304: Cannot find name 'n'.\n\
         src/Image.svelte(4,1): warning a11y_missing_attribute: `<img>` element should have an \
         alt attribute\nhttps://svelte.dev/e/a11y_missing_attribute\n\
         src/Open.svelte(5,1): error block_unclosed: Block was left open\n\
         https://svelte.dev/e/block_unclosed\n\
         src/Open.svelte(5,1): error check_rejected: Block was left open\n\
         https://svelte.dev/e/block_unclosed\n\
         src/Placement.svelte(2,19): error state_invalid_placement: `$state(...)` can only be \
         used as a variable declaration initializer, a class field declaration, or the first \
         assignment to a class field at the top level of the constructor.\n\
         https://svelte.dev/e/state_invalid_placement\n\
         src/Store.svelte(5,2): error global_reference_invalid: `$w` is an illegal variable \
         name. To reference a global variable called `$w`, use `globalThis.$w`\n\
         https://svelte.dev/e/global_reference_invalid\n\
         src/Style.svelte(3,2): warning css_unused_selector: Unused CSS selector \".unused\"\n\
         https://svelte.dev/e/css_unused_selector\n\
         \nFound 9 errors in 6 files.\n"
            .native(),
    );
}

/// A project with only warnings passes, and fails with `--fail-on-warnings`, as svelte-check
/// 4.7.8 exits with 1 under the same flag. The report is the same either way.
#[test]
fn typecheck_fails_on_warnings_when_asked() {
    let files = [(
        "src/Image.svelte",
        "<script lang=\"ts\">\n\tlet n = $state(1);\n</script>\n<img src=\"x.png\">\n",
    )];
    let warning = "src/Image.svelte(4,1): warning a11y_missing_attribute: `<img>` element should \
                   have an alt attribute\nhttps://svelte.dev/e/a11y_missing_attribute\n"
        .native();
    assert_eq!(check_with(&files, &[]), (Some(0), warning.clone()));
    assert_eq!(
        check_with(&files, &["--fail-on-warnings"]),
        (Some(1), warning)
    );
    let clean = [("src/Clean.svelte", "<p>a</p>\n")];
    assert_eq!(
        check_with(&clean, &["--fail-on-warnings"]),
        (Some(0), String::new())
    );
}

/// The `compilerOptions` of the nearest `svelte.config.*` reach the compile, as svelte-check
/// imports the file: `experimental.async` allows an `await`, and `runes` decides the mode.
/// svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_compiles_with_the_options_of_svelte_config() {
    const TSCONFIG: &str = r#"{"compilerOptions":{"strict":true,"module":"esnext",
"moduleResolution":"bundler","target":"esnext","types":[],"skipLibCheck":true},
"include":["src", "runes"]}"#;
    let report = check(&[
        ("tsconfig.json", TSCONFIG),
        (
            "svelte.config.js",
            "const config = { compilerOptions: { experimental: { async: true } } };\n\
             export default config;\n",
        ),
        (
            "src/Await.svelte",
            "<script lang=\"ts\">\n\tconst n = await Promise.resolve(1);\n</script>\n\n\
             <p>{await Promise.resolve(n)}</p>\n",
        ),
        (
            "runes/svelte.config.mjs",
            "export default { compilerOptions: { runes: true } };\n",
        ),
        (
            "runes/Count.svelte",
            "<script lang=\"ts\">\n\tlet count = 0;\n</script>\n\n\
             <button onclick={() => count++}>{count}</button>\n",
        ),
    ]);
    assert_eq!(
        report,
        "runes/Count.svelte(2,6): warning non_reactive_update: `count` is updated, but is not \
         declared with `$state(...)`. Changing its value will not correctly trigger updates\n\
         https://svelte.dev/e/non_reactive_update\n"
            .native(),
    );
}

/// The Svelte options a `vite.config.*` passes the `SvelteKit` or Svelte plugin reach the compile,
/// as svelte-check takes them from Vite before any `svelte.config.*`: `runes`,
/// `experimental.async` and `warningFilter`, over those of the `svelte.config.*` beside it, which
/// the Svelte plugin reads too. svelte-check 4.7.8, with `@sveltejs/kit` 3.5.3,
/// `@sveltejs/vite-plugin-svelte` 7.3.3 and Vite 8.4.4 installed, reports these lines.
#[test]
fn typecheck_compiles_with_the_plugin_options_of_vite_config() {
    const TSCONFIG: &str = r#"{"compilerOptions":{"strict":true,"module":"esnext",
"moduleResolution":"bundler","target":"esnext","types":[],"skipLibCheck":true},
"include":["kit/src", "vps/src"]}"#;
    let awaits = "<p>{await Promise.resolve(1)}</p>\n<img src=\"x.png\">\n";
    let legacy = "<script>\n\texport let name;\n</script>\n\n{name}\n";
    let report = check(&[
        ("tsconfig.json", TSCONFIG),
        (
            "kit/vite.config.ts",
            "import { sveltekit } from '@sveltejs/kit/vite';\n\
             import { defineConfig } from 'vite';\n\n\
             export default defineConfig({\n\tplugins: [sveltekit({ compilerOptions: { \
             runes: true, experimental: { async: true }, warningFilter: (warning) => \
             warning.code !== 'a11y_missing_attribute' } })]\n});\n",
        ),
        ("kit/src/Await.svelte", awaits),
        ("kit/src/Legacy.svelte", legacy),
        (
            "vps/vite.config.js",
            "import { svelte } from '@sveltejs/vite-plugin-svelte';\n\n\
             export default {\n\tplugins: [svelte({ compilerOptions: { runes: true } })]\n};\n",
        ),
        (
            "vps/svelte.config.js",
            "export default { compilerOptions: { runes: false, experimental: { async: true } } \
             };\n",
        ),
        ("vps/src/Await.svelte", awaits),
        ("vps/src/Legacy.svelte", legacy),
    ]);
    let legacy_export = |directory: &str| {
        format!(
            "{directory}/src/Legacy.svelte(2,2): error legacy_export_invalid: Cannot use `export \
             let` in runes mode — use `$props()` instead\n\
             https://svelte.dev/e/legacy_export_invalid\n"
        )
    };
    assert_eq!(
        report,
        format!(
            "{}vps/src/Await.svelte(2,1): warning a11y_missing_attribute: `<img>` element should \
             have an alt attribute\nhttps://svelte.dev/e/a11y_missing_attribute\n{}\n\
             Found 2 errors in 2 files.\n",
            legacy_export("kit"),
            legacy_export("vps"),
        )
        .native(),
    );
}

/// A static `experimental.async` that is no boolean fails every compile at its start, as Svelte
/// validates its options first. svelte-check 4.7.8 reports this line.
#[test]
fn typecheck_reports_an_invalid_option_of_svelte_config() {
    let report = check(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"types":[],"skipLibCheck":true},
"include":["src"]}"#,
        ),
        (
            "svelte.config.js",
            "export default { compilerOptions: { experimental: { async: 'yes' } } };\n",
        ),
        ("src/A.svelte", "<p>a</p>\n"),
    ]);
    assert_eq!(
        report,
        "src/A.svelte(1,1): error options_invalid_value: Invalid compiler option: \
         experimental.async should be true or false, if specified\n\
         https://svelte.dev/e/options_invalid_value\n\nFound 1 error in 1 file.\n"
            .native(),
    );
}

/// The config's `warningFilter` drops the compiler's warnings it rejects, as `compile` does with
/// it, read without running it. svelte-check 4.7.8 reports this line.
#[test]
fn typecheck_drops_the_warnings_the_warning_filter_of_svelte_config_rejects() {
    let report = check(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"types":[],"skipLibCheck":true},
"include":["src"]}"#,
        ),
        (
            "svelte.config.js",
            "const ignored = ['css_unused_selector'];\nexport default { compilerOptions: { \
             warningFilter: (w) => !w.code.startsWith('a11y') && !ignored.includes(w.code) } };\n",
        ),
        (
            "src/A.svelte",
            "<script lang=\"ts\">\n\tlet { n }: { n: number } = $props();\n\tconst m = n;\n\
             </script>\n<img src=\"x.png\">\n<p class=\"a\">{m}</p>\n<style>\n\t.b { color: red; \
             }\n</style>\n",
        ),
    ]);
    assert_eq!(
        report,
        "src/A.svelte(3,12): warning state_referenced_locally: This reference only captures the \
         initial value of `n`. Did you mean to reference it inside a `$derived(...)` instead?\n\
         https://svelte.dev/e/state_referenced_locally\n"
            .native(),
    );
}

/// svelte-check transpiles a TypeScript script as the Svelte config says, or itself without one,
/// before Svelte refuses what has a runtime value; a decorator stays. svelte-check 4.8.2 reports
/// these lines.
#[test]
fn typecheck_refuses_only_the_typescript_a_preprocessor_leaves() {
    let refused = |config: Option<&str>, script: &str| {
        let component = format!("<script module lang=\"ts\">\n\t{script}\n</script>\n");
        let mut files = vec![("src/A.svelte", component.as_str())];
        files.extend(config.map(|config| ("svelte.config.js", config)));
        check(&files)
            .lines()
            .filter(|line| line.contains("error typescript_invalid_feature"))
            .count()
    };
    let import = "import { vitePreprocess } from \"@sveltejs/vite-plugin-svelte\";\n";
    let plain = format!("{import}export default {{ preprocess: vitePreprocess() }};\n");
    let scripts =
        format!("{import}export default {{ preprocess: vitePreprocess({{ script: true }}) }};\n");
    for (script, left) in [
        ("export enum E { A }", 0),
        (
            "declare module \"svelte\" { export const extra: number; }",
            0,
        ),
        ("export class K { constructor(private x: number) {} }", 0),
        ("export class K { accessor x = 1; }", 1),
        (
            "export enum E { A }\n\texport class K { accessor x = 1; }",
            1,
        ),
    ] {
        assert_eq!(refused(None, script), left, "{script}");
        assert_eq!(refused(Some(&scripts), script), left, "{script}");
        assert_eq!(refused(Some(&plain), script), 1, "{script}");
    }
}

/// A preprocessor takes each script by its own `lang`, and a Vite config without a Svelte plugin
/// leaves the config above it. svelte-check 4.8.2 reports these lines.
#[test]
fn typecheck_transpiles_only_the_scripts_a_configured_preprocessor_takes() {
    let script = "<script lang=\"ts\">\n\tenum E { A }\n</script>\n\n{E.A}\n";
    let mixed = "<script module>\n\tenum E { A }\n</script>\n\n<script lang=\"ts\">\n\t\
                 enum F { A }\n</script>\n\n{E.A}{F.A}\n";
    let plain = "export default {};\n";
    let cells: [(&[(&str, &str)], usize); 4] = [
        (&[("src/A.svelte", mixed)], 1),
        (&[("src/A.svelte", script)], 0),
        (&[("src/A.svelte", script), ("svelte.config.ts", plain)], 1),
        (
            &[
                ("src/A.svelte", script),
                ("src/vite.config.js", plain),
                ("svelte.config.js", plain),
            ],
            1,
        ),
    ];
    for (files, refused) in cells {
        let report = check(files);
        let count = report.matches("error typescript_invalid_feature").count();
        assert_eq!(count, refused, "{files:?}\n{report}");
    }
}
