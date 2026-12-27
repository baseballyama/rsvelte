//! `ts.check` over a script that imports a Vue component. The expected findings are vue-tsc
//! 3.4.3's, but for the path in a TS7016 message, which the report writes from the project's root
//! where vue-tsc writes it whole.

use rsvelte_test_harness::NodePackages;

use crate::typecheck::{Native, Project, text, typescript};

const TYPESCRIPT: &str =
    "<script setup lang=\"ts\">\nconst a = 1;\n</script>\n\n<template>{{ a }}</template>\n";
const JAVASCRIPT: &str =
    "<script setup>\nconst a = 1;\n</script>\n\n<template>{{ a }}</template>\n";

/// A project whose `src/use.ts` assigns the default export of `specifier` to a `string`, with
/// `options` added to the tsconfig and `files` beside.
fn project(specifier: &str, options: &str, files: &[(&str, &str)]) -> Project {
    let packages = NodePackages::locate();
    let (program, arguments) = packages.type_checker();
    let command: Vec<String> = std::iter::once(program.to_string_lossy().into_owned())
        .chain(arguments)
        .collect();
    let config = serde_json::json!({ "plugins": {
        "typescript.check": { "command": command },
        "vue.check": {
            "vue": packages.package("vue"),
            "contentMapper": rsvelte_test_harness::shipped_content_mapper(),
        },
    }});
    let tsconfig = format!(
        r#"{{"compilerOptions":{{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"noEmit":true{options}}},"include":["src"]}}"#
    );
    let script = format!("import Comp from \"{specifier}\";\nexport const c: string = Comp;\n");
    let config = config.to_string();
    let mut all = vec![
        ("rsvelte.config.json", config.as_str()),
        ("tsconfig.json", &tsconfig),
        ("src/use.ts", &script),
    ];
    all.extend_from_slice(files);
    Project::new(&all)
}

/// The findings of `src/use.ts` in what `rsvelte-dev` prints with `arguments`.
fn findings_of_use(project: &Project, arguments: &[&str]) -> serde_json::Value {
    let output = crate::rsvelte_dev(&project.0.0)
        .args(arguments)
        .output()
        .expect("run rsvelte-dev");
    // On Windows the report keeps a message's path whole, as TypeScript writes it.
    let root = format!("{}/", typescript(&project.0.0));
    let stdout = text(&output.stdout).replace(&root, "");
    let section = stdout
        .split("// ")
        .find_map(|section| {
            let (header, rest) = section.split_once('\n')?;
            (header.replace('\\', "/"))
                .ends_with("src/use.ts ts.check/default json")
                .then_some(rest)
        })
        .unwrap_or_else(|| {
            panic!(
                "no findings of src/use.ts: {stdout}{}",
                text(&output.stderr)
            )
        });
    serde_json::from_str(section.trim_end()).expect("findings are JSON")
}

/// What `rsvelte-dev run` finds in `src/use.ts` beside `src/Comp.vue` (`component`).
fn findings_of_an_import(component: &str, options: &str) -> serde_json::Value {
    let project = project("./Comp.vue", options, &[("src/Comp.vue", component)]);
    let run = [
        "run",
        "src/use.ts",
        "src/Comp.vue",
        "--task",
        "ts.check/default",
    ];
    findings_of_use(&project, &run)
}

fn not_a_string() -> serde_json::Value {
    serde_json::json!([{
        "code": 2322,
        "message": "Type 'DefineComponent<{}, {}, {}, {}, {}, ComponentOptionsMixin, \
                    ComponentOptionsMixin, {}, string, PublicProps, ToResolvedProps<{}, {}>, \
                    ... 8 more ..., any>' is not assignable to type 'string'.",
        "start": { "line": 1, "character": 13 },
        "end": { "line": 1, "character": 14 },
    }])
}

fn untyped(specifier: &str, file: &str) -> serde_json::Value {
    serde_json::json!([{
        "code": 7016,
        "message": format!(
            "Could not find a declaration file for module '{specifier}'. '{file}' implicitly has \
             an 'any' type."
        ),
        "start": { "line": 0, "character": 17 },
        "end": { "line": 0, "character": 19 + specifier.len() },
    }])
}

/// vue-tsc reads a TypeScript component as the `defineComponent` it exports.
#[test]
fn an_import_of_a_typescript_component_reads_its_default_export() {
    assert_eq!(findings_of_an_import(TYPESCRIPT, ""), not_a_string());
}

/// vue-tsc reads a JavaScript component as a JavaScript file: untyped without `allowJs`, else
/// the `defineComponent` it exports, with `checkJs` or not.
#[test]
fn an_import_of_a_javascript_component_reads_as_javascript() {
    assert_eq!(
        findings_of_an_import(JAVASCRIPT, ""),
        untyped("./Comp.vue", "src/Comp.vue")
    );
    for options in [r#","allowJs":true"#, r#","allowJs":true,"checkJs":true"#] {
        assert_eq!(
            findings_of_an_import(JAVASCRIPT, options),
            not_a_string(),
            "{options}"
        );
    }
}

/// A project check reads the components its tsconfig selects, as vue-tsc does.
#[test]
fn the_project_check_selects_the_components_of_the_tsconfig() {
    for (component, expected) in [
        (TYPESCRIPT, not_a_string()),
        (JAVASCRIPT, untyped("./Comp.vue", "src/Comp.vue")),
    ] {
        let project = project("./Comp.vue", "", &[("src/Comp.vue", component)]);
        assert_eq!(
            findings_of_use(&project, &["check"]),
            expected,
            "{component}"
        );
    }
}

/// The content mapper projects a component of a package, which no store holds, as vue-tsc reads
/// it.
#[test]
fn a_component_of_a_package_reads_through_the_content_mapper() {
    for (component, expected) in [
        (TYPESCRIPT, not_a_string()),
        (
            JAVASCRIPT,
            untyped("dep/Comp.vue", "node_modules/dep/Comp.vue"),
        ),
    ] {
        let project = project(
            "dep/Comp.vue",
            "",
            &[
                ("src/Local.vue", TYPESCRIPT),
                (
                    "node_modules/dep/package.json",
                    r#"{"name":"dep","type":"module"}"#,
                ),
                ("node_modules/dep/Comp.vue", component),
            ],
        );
        assert_eq!(
            findings_of_use(&project, &["check"]),
            expected,
            "{component}"
        );
    }
}

/// The same where the project has no component of its own.
#[test]
fn a_component_of_a_package_is_found_without_a_component_in_the_project() {
    for (component, expected) in [
        (TYPESCRIPT, not_a_string()),
        (
            JAVASCRIPT,
            untyped("dep/Comp.vue", "node_modules/dep/Comp.vue"),
        ),
    ] {
        let project = project(
            "dep/Comp.vue",
            "",
            &[
                (
                    "node_modules/dep/package.json",
                    r#"{"name":"dep","type":"module"}"#,
                ),
                ("node_modules/dep/Comp.vue", component),
            ],
        );
        assert_eq!(
            findings_of_use(&project, &["check"]),
            expected,
            "{component}"
        );
    }
}

/// `rsvelte typecheck` checks the components of a project that installs `vue`, with nothing
/// configuring `vue.check`, and prints vue-tsc's line for an import of a JavaScript one.
#[test]
fn typecheck_checks_the_components_of_a_project_that_installs_vue() {
    let config =
        crate::typecheck::typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("rsvelte.config.json", &config),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"noEmit":true},"include":["src"]}"#,
        ),
        ("src/Comp.vue", JAVASCRIPT),
        (
            "src/use.ts",
            "import Comp from \"./Comp.vue\";\nexport const c: string = Comp;\n",
        ),
    ]);
    std::fs::create_dir_all(project.0.join("node_modules")).expect("node_modules");
    crate::typecheck::link(
        NodePackages::locate().package("vue"),
        project.0.join("node_modules/vue"),
    );
    let output = project.rsvelte(&["typecheck"]);
    let component = typescript(&project.0.join("src/Comp.vue"));
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        format!(
            "src/use.ts(1,18): error TS7016: Could not find a declaration file for module \
             './Comp.vue'. '{component}' implicitly has an 'any' type.\n\nFound 1 error in 1 \
             file.\n"
        )
        .native()
    );
    assert_eq!(output.status.code(), Some(1));
}

/// Without `allowJs` and `noImplicitAny` a JavaScript component outside `include` is `any`, as
/// vue-tsc reads it.
#[test]
fn typecheck_reads_an_unloaded_vue_component_as_any() {
    let config =
        crate::typecheck::typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("rsvelte.config.json", &config),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"noEmit":true,"noImplicitAny":false},
"include":["src"]}"#,
        ),
        (
            "lib/Comp.vue",
            "<script setup>\ndefineProps([\"n\"]);\n</script>\n<template>{{ n }}</template>\n",
        ),
        (
            "src/use.ts",
            "import Comp from \"../lib/Comp.vue\";\nexport const c: string = Comp;\n",
        ),
    ]);
    std::fs::create_dir_all(project.0.join("node_modules")).expect("node_modules");
    crate::typecheck::link(
        NodePackages::locate().package("vue"),
        project.0.join("node_modules/vue"),
    );
    let output = project.rsvelte(&["typecheck"]);
    let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(!report.contains("error"), "{report}");
}
