//! What `rsvelte typecheck` reads through an import of an untyped JavaScript component.

use crate::typecheck::{Native, Project, link, text, typecheck_config, typescript};

/// The report of a project whose `src/use.ts` is `script`, with the component at `file`, and with
/// `options` after its compiler options.
fn report_of(options: &str, script: &str, (file, component): (&str, &str)) -> (Project, String) {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let tsconfig = format!(
        r#"{{"compilerOptions":{{"strict":true,"module":"esnext","moduleResolution":"bundler",
"skipLibCheck":true,"types":[]{options}}},"include":["src"]}}"#
    );
    let project = Project::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.json", &tsconfig),
        ("src/use.ts", script),
        (
            "node_modules/dep/package.json",
            r#"{"name":"dep","type":"module","types":"index.d.ts"}"#,
        ),
        (
            "node_modules/dep/index.d.ts",
            "export { default as C, m } from \"./C.svelte\";\n",
        ),
        (file, component),
    ]);
    let output = project.rsvelte(&["typecheck"]);
    let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
    (project, report)
}

const RUNES: &str = "<script module>\n\texport const m = 1;\n</script>\n\n\
    <script>\n\tlet { n } = $props();\n</script>\n\n{n}\n";
const LEGACY: &str = "<script module>\n\texport const m = 1;\n</script>\n\n\
    <script>\n\texport let n;\n</script>\n\n{n}\n";
const ALLOWED: &str = r#","allowJs":true"#;

/// An import of untyped JavaScript is `any`, whether the projection covers the component or not:
/// one with `export let` has only a stand-in. A package's component is no document of the run.
/// The expected lines are svelte-check 4.8.2's.
#[test]
fn typecheck_reads_an_untyped_import_as_any() {
    let package = ("dep/C.svelte", "node_modules/dep/C.svelte");
    let local = ("./C.svelte", "src/C.svelte");
    let cells = [
        ("", local, LEGACY),
        ("", package, LEGACY),
        ("", package, RUNES),
        (ALLOWED, package, LEGACY),
        (ALLOWED, package, RUNES),
    ];
    for (options, (specifier, file), component) in cells {
        let script = format!("import C from \"{specifier}\";\nexport const c: string = C;\n");
        let (project, report) = report_of(options, &script, (file, component));
        assert_eq!(
            report,
            format!(
                "src/use.ts(1,15): error TS7016: Could not find a declaration file for \
                 module '{specifier}'. '{}' implicitly has an 'any' type.\n\n\
                 Found 1 error in 1 file.\n",
                typescript(&project.0.join(file))
            )
            .native(),
            "{options} {specifier} {component}"
        );
    }
}

/// A package's component keeps the type of its default export and its other names, which its
/// declarations, a namespace and a dynamic import read. svelte-check 4.8.2 reports nothing for
/// the first script, and only a TS7016 for each other.
#[test]
fn typecheck_reads_every_name_of_an_untyped_package_component() {
    let cells = [
        (
            "import { C, m } from \"dep\";\nexport let c: C;\nexport const n: number = m;\n",
            0,
        ),
        (
            "import * as ns from \"dep/C.svelte\";\nexport const n: number = ns.m;\n",
            1,
        ),
        (
            "export const n: number = (await import(\"dep/C.svelte\")).m;\n",
            1,
        ),
        ("export { default as C, m } from \"dep/C.svelte\";\n", 1),
    ];
    for options in ["", ALLOWED] {
        for component in [RUNES, LEGACY] {
            for (script, untyped) in cells {
                let file = ("node_modules/dep/C.svelte", component);
                let (_project, report) = report_of(options, script, file);
                let count = |name: &str| report.matches(name).count();
                assert_eq!(
                    (count("error TS7016"), count("error TS")),
                    (untyped, untyped),
                    "{options} {script}\n{report}"
                );
            }
        }
    }
}

/// A TypeScript component is typed whether or not JavaScript is, so its stand-in is no `any`.
#[test]
fn typecheck_keeps_the_type_of_a_typescript_stand_in() {
    let (_project, report) = report_of(
        "",
        "import C from \"./C.svelte\";\nexport const c: string = C;\n",
        (
            "src/C.svelte",
            "<script lang=\"ts\">\n\texport let n: number;\n</script>\n\n{n}\n",
        ),
    );
    assert!(report.contains("use.ts(2,14): error TS2322"), "{report}");
}

/// With `allowJs` a linked package's component is `any` unless a file beside it loads it. The
/// component is in the project's directory, which the check reads whole.
#[test]
fn typecheck_reads_a_linked_package_component_as_any_unless_a_file_loads_it() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    for (declarations, code) in [
        ("export {};\n", "(1,15): error TS7016"),
        (
            "export { default as C } from \"./C.svelte\";\n",
            "(3,14): error TS2322",
        ),
        // Through a component it loads.
        (
            "export { default as W } from \"./W.svelte\";\n",
            "(3,14): error TS2322",
        ),
    ] {
        let project = Project::new(&[
            ("rsvelte.config.json", &config),
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true},"include":["src"]}"#,
            ),
            (
                "src/use.ts",
                "import C from \"dep/C.svelte\";\nimport \"dep\";\nexport const c: string = C;\n",
            ),
            (
                "packages/dep/package.json",
                r#"{"name":"dep","type":"module","types":"index.d.ts"}"#,
            ),
            ("packages/dep/index.d.ts", declarations),
            ("packages/dep/C.svelte", LEGACY),
            (
                "packages/dep/W.svelte",
                "<script>\n\timport C from \"./C.svelte\";\n</script>\n\n<C n={1} />\n",
            ),
        ]);
        std::fs::create_dir_all(project.0.join("node_modules")).expect("node_modules");
        link("../packages/dep", project.0.join("node_modules/dep"));
        let report = text(&project.rsvelte(&["typecheck"]).stdout);
        assert!(report.contains(code), "{report}");
        assert!(report.contains("Found 1 error in 1 file."), "{report}");
    }
}

/// Without `noImplicitAny` TypeScript reads the JavaScript it does not load as `any` and says
/// nothing. It loads what the tsconfig selects and, with `allowJs`, what the project imports.
#[test]
fn typecheck_reads_unloaded_javascript_as_any_without_no_implicit_any() {
    let package = ("dep/C.svelte", "node_modules/dep/C.svelte");
    let local = ("./C.svelte", "src/C.svelte");
    let unselected = ("../lib/C.svelte", "lib/C.svelte");
    let loose = r#","noImplicitAny":false"#;
    let both = r#","noImplicitAny":false,"allowJs":true"#;
    for (options, loaded) in [(loose, 0), (both, 1)] {
        for component in [RUNES, LEGACY] {
            for ((specifier, file), errors) in [(package, 0), (local, 1), (unselected, loaded)] {
                let script =
                    format!("import C from \"{specifier}\";\nexport const c: string = C;\n");
                let (_project, report) = report_of(options, &script, (file, component));
                let count = |name: &str| report.matches(name).count();
                assert_eq!(
                    (count("use.ts(2,14): error TS2322"), count("error TS")),
                    (errors, errors),
                    "{options} {specifier} {component}\n{report}"
                );
            }
        }
    }
}

/// svelte-check 4.8.2 reports each `import()` in a type at its specifier.
#[test]
fn typecheck_reports_an_untyped_import_in_a_type() {
    let script = "export type A = typeof import(\"dep/C.svelte\");\n\
                  export type B = import(\"dep/C.svelte\").default;\n\
                  export type C = import(\"dep\").C;\n";
    for component in [RUNES, LEGACY] {
        let file = ("node_modules/dep/C.svelte", component);
        let (_project, report) = report_of("", script, file);
        for at in ["1,31", "2,24"] {
            let finding = format!("use.ts({at}): error TS7016");
            assert!(report.contains(&finding), "{at} {component}\n{report}");
        }
        assert!(report.contains("Found 2 errors in 1 file."), "{report}");
    }
}

/// Where TypeScript checks a JavaScript component, its untyped imports are errors too.
#[test]
fn typecheck_reports_an_untyped_import_of_checked_javascript() {
    let package = ("node_modules/dep/C.svelte", RUNES);
    let checked = r#","checkJs":true"#;
    let cells = [
        (checked, "", 1),
        (checked, "// @ts-nocheck\n", 0),
        (ALLOWED, "", 0),
        (ALLOWED, "// @ts-check\n", 1),
    ];
    for (options, directive, errors) in cells {
        let (project, _) = report_of(options, "export {};\n", package);
        let page = format!(
            "<script>\n{directive}\timport C from \"dep/C.svelte\";\n</script>\n\n<C n={{1}} />\n"
        );
        std::fs::write(project.0.join("src/Page.svelte"), page).expect("a page");
        let report = text(&project.rsvelte(&["typecheck"]).stdout);
        let count = |name: &str| report.matches(name).count();
        assert_eq!(
            (count("error TS7016"), count("error TS")),
            (errors, errors),
            "{options} {directive}\n{report}"
        );
    }
}

/// An untyped module cannot be augmented, even where its import is no error. A file that is no
/// module declares the module instead.
#[test]
fn typecheck_reports_the_augmentation_of_an_untyped_component() {
    let augmentation = "declare module \"dep/C.svelte\" {\n\texport const extra: number;\n}\n";
    let module = format!("import C from \"dep/C.svelte\";\nexport {{ C }};\n{augmentation}");
    let silenced = module.replace("declare", "// @ts-expect-error\ndeclare");
    let package = ("node_modules/dep/C.svelte", RUNES);
    let loose = r#","noImplicitAny":false"#;
    for (options, script, codes) in [
        ("", module.as_str(), ["TS7016", "TS2665"].as_slice()),
        (loose, module.as_str(), &["TS2665"]),
        ("", augmentation, &[]),
        (loose, &silenced, &[]),
    ] {
        let (_project, report) = report_of(options, script, package);
        assert_eq!(report.matches("error TS").count(), codes.len(), "{report}");
        for code in codes {
            assert!(report.contains(&format!("error {code}: ")), "{report}");
        }
    }
}

/// The directives that silence what the checker finds silence an untyped import too.
#[test]
fn typecheck_silences_an_untyped_import_where_a_directive_does() {
    let package = ("node_modules/dep/C.svelte", RUNES);
    let import = "import C from \"dep/C.svelte\";";
    let cells = [
        ("ts", "// @ts-ignore", import, None),
        ("ts", "// @ts-expect-error", import, None),
        ("ts", "/* @ts-ignore */", import, None),
        ("ts", "let a;", import, Some("TS7016")),
        ("ts", "// @ts-expect-error", "let b;", Some("TS2578")),
        ("js", "// @ts-ignore", import, None),
        ("js", "// @ts-expect-error", import, None),
        ("js", "let a;", import, Some("TS7016")),
    ];
    for (language, before, line, code) in cells {
        let options = r#","checkJs":true"#;
        let script = format!("{before}\n{line}\nexport {{}};\n");
        let (project, report) = if language == "ts" {
            report_of(options, &script, package)
        } else {
            report_of(options, "export {};\n", package)
        };
        let page = format!("<script lang=\"{language}\">\n\t{before}\n\t{line}\n</script>\n");
        std::fs::write(project.0.join("src/Page.svelte"), page).expect("a page");
        let report = format!("{report}{}", text(&project.rsvelte(&["typecheck"]).stdout));
        let errors = report.matches("error TS").count();
        let expected = match (code, language) {
            (None, _) => 0,
            // Alone, then beside the page, which has it too.
            (Some(_), "ts") => 3,
            (Some(_), _) => 1,
        };
        assert_eq!(errors, expected, "{language} {before} {line}\n{report}");
        assert!(code.is_none_or(|code| report.contains(code)), "{report}");
    }
    let script = format!("// why\n// @ts-nocheck\n{import}\nexport {{ C }};\n");
    let (_project, report) = report_of("", &script, package);
    assert!(!report.contains("error TS"), "{report}");
}

/// A component TypeScript does not load is `any` as a type too.
#[test]
fn typecheck_reads_unloaded_javascript_as_a_type() {
    let script = "export type C = import(\"../lib/C.svelte\").default;\n";
    let options = r#","noImplicitAny":false"#;
    let (_project, report) = report_of(options, script, ("lib/C.svelte", RUNES));
    assert!(!report.contains("error"), "{report}");
}

/// A package's component is `any` beyond `maxNodeModuleJsDepth`, whatever else the options report.
#[test]
fn typecheck_reads_a_package_component_as_any_under_unused_parameter_checks() {
    let script = "import C from \"dep/C.svelte\";\nexport const c: string = C;\n";
    let options = r#","allowJs":true,"noImplicitAny":false,"noUnusedParameters":true"#;
    let package = ("node_modules/dep/C.svelte", RUNES);
    let (_project, report) = report_of(options, script, package);
    assert!(!report.contains("error"), "{report}");
}

/// An untyped module is `any` as a whole, whatever its importers read of it: names it does not
/// export, a `@typedef` of its script, the module itself, types and namespaces. svelte-check 4.8.2
/// reports only the directive.
#[test]
fn typecheck_reads_everything_of_an_untyped_module_as_any() {
    let component = "<script module>\n\t/** @typedef {{ z: number }} TD */\n\texport const m = 1;\n\
                     </script>\n";
    let script = "import C, { m, nope } from \"dep/C.svelte\";\n\
                  import * as ns from \"dep/C.svelte\";\n\
                  export { other } from \"dep/C.svelte\";\n\
                  export type { TD as T9 } from \"dep/C.svelte\";\n\
                  type m = string;\n\
                  export type A = [import(\"dep/C.svelte\").TD, C.Foo, C<string>, ns.Bar, nope];\n\
                  export const all: string[] = [C, nope, ns, ns.a, ns[\"b\"], ns()];\n\
                  export const p: Promise<{ load: number }> = import(\"dep/C.svelte\");\n\
                  export let own: m = \"\";\nexport * as barrel from \"dep/C.svelte\";\n\
                  import { barrel } from \"./use\";\nexport let b: [barrel.Foo, barrel.default];\n\
                  // @ts-expect-error\nexport const e = 1;\n";
    let loose = r#","noImplicitAny":false"#;
    let (_project, report) = report_of(loose, script, ("node_modules/dep/C.svelte", component));
    assert!(report.contains("use.ts(13,1): error TS2578"), "{report}");
    assert!(report.contains("Found 1 error in 1 file."), "{report}");
}

/// The `JSDoc` of a checked JavaScript file imports a module as its code does; TypeScript checks
/// neither where it checks no JavaScript.
#[test]
fn typecheck_reports_an_untyped_import_of_a_javascript_file_where_it_is_checked() {
    let package = ("node_modules/dep/C.svelte", RUNES);
    let script = "import C from \"dep/C.svelte\";\n\
                  /** @type {import(\"dep/C.svelte\").default} */\nexport let a = C;\n\
                  /**\n * @import { m } from \"dep/C.svelte\"\n * @param {m} b\n */\n\
                  export function f(b) {\n\treturn b;\n}\n";
    let checked = r#","checkJs":true"#;
    let at: &[&str] = &["(1,15)", "(2,19)", "(5,23)"];
    for (options, directive, expected) in [
        (checked, "", at),
        (checked, "// @ts-nocheck\n", &[]),
        (ALLOWED, "", &[]),
        (
            ALLOWED,
            "/* a license */\n// @TS-Check: on\n",
            &["(3,15)", "(4,19)", "(7,23)"],
        ),
    ] {
        let (project, _) = report_of(options, "export {};\n", package);
        for name in ["p.js", "q.svelte.js"] {
            let script = format!("{directive}{script}");
            std::fs::write(project.0.join("src").join(name), script).expect("a script");
        }
        let report = text(&project.rsvelte(&["typecheck"]).stdout);
        for name in ["p.js", "q.svelte.js"] {
            for at in expected {
                let finding = format!("{name}{at}: error TS7016");
                assert!(report.contains(&finding), "{finding} {options}\n{report}");
            }
        }
        let count = report.matches("error TS").count();
        assert_eq!(count, expected.len() * 2, "{options} {directive}\n{report}");
    }
}

/// What a JavaScript `require` of another module reports stays beside an untyped import.
/// svelte-check 4.8.2 reports these lines.
#[test]
fn typecheck_keeps_the_errors_of_a_require_beside_an_untyped_import() {
    let package = ("node_modules/dep/C.svelte", RUNES);
    let (project, _) = report_of(ALLOWED, "export {};\n", package);
    let write = |name: &str, text: &str| {
        std::fs::write(project.0.join("src").join(name), text).expect("a file");
    };
    write("typed.ts", "export const known = 1;\n");
    write(
        "p.js",
        "// @ts-check\nconst { nope } = require(\"./typed\");\n\
         export const load = () => [nope, import(\"dep/C.svelte\")];\n",
    );
    let report = text(&project.rsvelte(&["typecheck"]).stdout);
    for line in ["p.js(2,9): error TS2305", "p.js(3,41): error TS7016"] {
        assert!(report.contains(line), "{line}\n{report}");
    }
    assert!(report.contains("Found 2 errors in 1 file."), "{report}");
}
