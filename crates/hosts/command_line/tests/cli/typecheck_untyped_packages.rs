//! `rsvelte typecheck` where `allowJs` loads JavaScript but a JavaScript component a package's
//! import reaches stays untyped, as `maxNodeModuleJsDepth` decides.

use crate::typecheck::{Native, Project, link, text, typecheck_config, typescript};

/// A project whose page imports a JavaScript component and a TypeScript one through a linked
/// package, and a JavaScript component by its path, under `compilerOptions` `options`. Beside
/// them, `app/other/Loose.svelte` and `dep/more/Unreached.svelte` are JavaScript components that
/// the tsconfig does not select and nothing imports.
fn project(options: &str) -> Project {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let annotated = "<script>\n\tlet { n }: { n: number } = $props();\n</script>\n\n{n}\n";
    let tsconfig = format!(
        r#"{{"compilerOptions":{{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true{options}}},"include":["src"]}}"#
    );
    let project = Project::new(&[
        ("app/rsvelte.config.json", &config),
        ("app/tsconfig.json", &tsconfig),
        ("app/src/Annotated.svelte", annotated),
        (
            "app/src/Page.svelte",
            "<script lang=\"ts\">\n\timport Linked from \"dep/src/Annotated.svelte\";\n\
             \timport Typed from \"dep/src/Typed.svelte\";\n\
             \timport Local from \"./Annotated.svelte\";\n</script>\n\n\
             <Linked n=\"s\" /><Typed n=\"s\" /><Local n=\"s\" />\n",
        ),
        ("dep/package.json", r#"{"name":"dep","type":"module"}"#),
        ("app/other/Loose.svelte", annotated),
        ("dep/src/Annotated.svelte", annotated),
        ("dep/more/Unreached.svelte", annotated),
        (
            "dep/src/Typed.svelte",
            "<script lang=\"ts\">\n\tlet { n }: { n: number } = $props();\n</script>\n\n{n}\n",
        ),
    ]);
    let app = project.0.join("app");
    std::fs::create_dir_all(app.join("node_modules")).expect("node_modules");
    link("../../dep", app.join("node_modules/dep"));
    project
}

/// The local JavaScript component's lines: the compiler's error, which oxc words and places as its
/// own parser does where svelte-check reports acorn's at 2:11, then TypeScript's. The compiler
/// checks no file outside the project's directory, as svelte-check finds none there.
const LOCAL: &str = "src/Annotated.svelte(2,6): error js_parse_error: Missing initializer in \
                     destructuring declaration (did you forget to add `lang=\"ts\"`?)\n\
                     https://svelte.dev/e/js_parse_error\n\
                     src/Annotated.svelte(2,12): error TS8008: Type aliases can only be used in \
                     TypeScript files.\n";
const TYPED: &str = "src/Page.svelte(7,24): error TS2322: Type 'string' is not assignable to type \
                     'number'.\n\
                     src/Page.svelte(7,39): error TS2322: Type 'string' is not assignable to type \
                     'number'.\n";

/// With `allowJs`, TypeScript loads the JavaScript component a relative import reaches, and not
/// the one a search of `node_modules` finds: that import reports TS7016, the component is not
/// checked, and its props are not typed. The TypeScript component of the package stays typed.
/// The expected lines are svelte-check 4.7.8's.
#[test]
fn typecheck_reads_a_package_javascript_component_as_untyped_where_javascript_is_allowed() {
    let project = project("");
    let output = project.rsvelte_in("app", &["typecheck"]);
    let linked = project.0.join("dep/src/Annotated.svelte");
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        format!(
            "{LOCAL}src/Page.svelte(2,21): error TS7016: Could not find a declaration file for \
             module 'dep/src/Annotated.svelte'. '{}' implicitly has an 'any' type.\n\
             {TYPED}\nFound 5 errors in 2 files.\n",
            typescript(&linked)
        )
        .native()
    );
}

/// `maxNodeModuleJsDepth` 1 loads the package's JavaScript component, so it is checked and
/// typed as the local one is. The expected lines are svelte-check 4.7.8's.
#[test]
fn typecheck_loads_a_package_javascript_component_within_the_node_module_javascript_depth() {
    let project = project(r#","maxNodeModuleJsDepth":1"#);
    let output = project.rsvelte_in("app", &["typecheck"]);
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        format!(
            "{LOCAL}../dep/src/Annotated.svelte(2,12): error TS8008: Type aliases can only be \
             used in TypeScript files.\n\
             src/Page.svelte(7,9): error TS2322: Type 'string' is not assignable to type \
             'number'.\n\
             {TYPED}\nFound 6 errors in 3 files.\n"
        )
        .native()
    );
}

/// A JavaScript document of the run that the tsconfig does not select and the program does not
/// reach is checked as a root, inside or outside the package: only the one a search of
/// `node_modules` finds is not.
#[test]
fn a_javascript_component_the_program_does_not_reach_is_still_checked() {
    let project = project("");
    let documents = [
        "src/Page.svelte",
        "../dep/src/Annotated.svelte",
        "other/Loose.svelte",
        "../dep/more/Unreached.svelte",
    ];
    let mut arguments = vec!["run"];
    arguments.extend(documents);
    arguments.extend(["--task", "svelte.check/default"]);
    let output = crate::rsvelte_dev(project.0.join("app"))
        .args(&arguments)
        .output()
        .expect("rsvelte-dev runs");
    let stdout = text(&output.stdout);
    let codes: Vec<(&str, Vec<u64>)> = stdout
        .split("// ")
        .skip(1)
        .map(|part| {
            let (head, body) = part.split_once('\n').expect("a header line");
            let findings: serde_json::Value = serde_json::from_str(body).expect("findings");
            let codes = (findings.as_array().expect("a list").iter())
                .map(|finding| finding["code"].as_u64().expect("a code"))
                .collect();
            (head.split(' ').next().expect("a path"), codes)
        })
        .collect();
    assert_eq!(
        codes,
        [
            ("src/Page.svelte", vec![7016, 2322, 2322]),
            ("../dep/src/Annotated.svelte", vec![]),
            ("other/Loose.svelte", vec![8008]),
            ("../dep/more/Unreached.svelte", vec![8008]),
        ],
        "{stdout}{}",
        text(&output.stderr)
    );
}

const ICON: &str = "<svg width=\"16\" height=\"16\"></svg>\n";

/// A page that imports, through a linked package's barrel `.ts`, a component of the package and
/// one without `<script>` that both the barrel and that component import by their paths, beside
/// such a component of the project, under `compilerOptions` `options`.
fn barrel(options: &str) -> Project {
    crate::typecheck_linked_packages::linked(
        &format!(r#","types":["svelte"]{options}"#),
        &[
            (
                "app/src/App.svelte",
                "<script lang=\"ts\">\n  import { Wrapper, Icon } from 'dep/components';\n  \
                 import Local from './Local.svelte';\n</script>\n\n<Wrapper /><Icon /><Local />\n",
            ),
            ("app/src/Local.svelte", ICON),
            (
                "dep/package.json",
                r#"{"name":"dep","type":"module","exports":{
"./components":{"types":"./src/index.ts","svelte":"./src/index.ts"}},
"peerDependencies":{"svelte":"^5"}}"#,
            ),
            (
                "dep/src/index.ts",
                "export { default as Wrapper } from './Wrapper.svelte';\n\
                 export { default as Icon } from './Icon.svelte';\n",
            ),
            (
                "dep/src/Wrapper.svelte",
                "<script lang=\"ts\">\n  import Icon from './Icon.svelte';\n</script>\n\n\
                 <Icon />\n",
            ),
            ("dep/src/Icon.svelte", ICON),
        ],
    )
}

/// With `allowJs`, TypeScript loads a linked package's component that only imports by its path
/// reach, though the search of `node_modules` found the barrel that imports it: no import is
/// untyped. svelte-check 4.7.8 finds no error.
#[test]
fn typecheck_loads_a_linked_package_javascript_component_its_own_files_import_by_path() {
    let project = barrel(r#","allowJs":true"#);
    let output = project.rsvelte_in("app", &["typecheck"]);
    assert_eq!(
        (
            output.status.code(),
            format!("{}{}", text(&output.stdout), text(&output.stderr))
        ),
        (Some(0), String::new())
    );
}

/// Without `allowJs` every import of a component without `<script>` is untyped, in the project
/// and in the linked package. The expected lines are svelte-check 4.7.8's.
#[test]
fn typecheck_reads_every_javascript_component_as_untyped_where_javascript_is_not_allowed() {
    let project = barrel("");
    let output = project.rsvelte_in("app", &["typecheck"]);
    let untyped = |specifier: &str, file: &str| {
        format!(
            "error TS7016: Could not find a declaration file for module '{specifier}'. '{}' \
             implicitly has an 'any' type.",
            typescript(&project.0.join(file))
        )
    };
    let icon = "dep/src/Icon.svelte";
    assert_eq!(
        (
            output.status.code(),
            format!("{}{}", text(&output.stdout), text(&output.stderr))
        ),
        (
            Some(1),
            format!(
                "../dep/src/Wrapper.svelte(2,20): {}\n\
                 ../dep/src/index.ts(2,33): {}\n\
                 src/App.svelte(3,21): {}\n\
                 \nFound 3 errors in 3 files.\n",
                untyped("./Icon.svelte", icon),
                untyped("./Icon.svelte", icon),
                untyped("./Local.svelte", "app/src/Local.svelte"),
            )
            .native()
        )
    );
}

/// With `allowJs`, TypeScript loads the project's component without `<script>` that a relative
/// import reaches. svelte-check 4.7.8 finds no error.
#[test]
fn typecheck_loads_a_project_javascript_component_where_javascript_is_allowed() {
    let project = crate::typecheck_linked_packages::linked(
        r#","types":["svelte"],"allowJs":true"#,
        &[
            (
                "app/src/App.svelte",
                "<script lang=\"ts\">\n  import Local from './Local.svelte';\n</script>\n\n\
                 <Local />\n",
            ),
            ("app/src/Local.svelte", ICON),
        ],
    );
    let output = project.rsvelte_in("app", &["typecheck"]);
    assert_eq!(
        (
            output.status.code(),
            format!("{}{}", text(&output.stdout), text(&output.stderr))
        ),
        (Some(0), String::new())
    );
}

/// A JavaScript component inside a package's `node_modules` is no document of the run, so the run
/// reads its text to learn that it is JavaScript: its import reports TS7016, with or without
/// `allowJs`. Where `maxNodeModuleJsDepth` reaches the package, TypeScript loads it, and a
/// TypeScript component there stays typed. The expected lines are svelte-check 4.7.8's.
#[test]
fn typecheck_reads_a_javascript_component_inside_node_modules_as_untyped() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let page = "<script lang=\"ts\">\n\timport Plain from \"dep/src/Plain.svelte\";\n</script>\n\n\
                <Plain n=\"s\" />\n";
    let javascript = "<script>\n\tlet { n } = $props();\n</script>\n\n{n}\n";
    let typed = "<script lang=\"ts\">\n\tlet { n }: { n: number } = $props();\n</script>\n\n{n}\n";
    let cells = [
        ("", javascript, true),
        (r#","allowJs":true"#, javascript, true),
        (
            r#","allowJs":true,"maxNodeModuleJsDepth":1"#,
            javascript,
            false,
        ),
        ("", typed, false),
    ];
    for (options, component, untyped) in cells {
        let tsconfig = format!(
            r#"{{"compilerOptions":{{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[]{options}}},"include":["src"]}}"#
        );
        let project = Project::new(&[
            ("rsvelte.config.json", &config),
            ("tsconfig.json", &tsconfig),
            ("src/Page.svelte", page),
            (
                "node_modules/dep/package.json",
                r#"{"name":"dep","type":"module"}"#,
            ),
            ("node_modules/dep/src/Plain.svelte", component),
        ]);
        let plain = project.0.join("node_modules/dep/src/Plain.svelte");
        let output = project.rsvelte(&["typecheck"]);
        let expected = if untyped {
            format!(
                "src/Page.svelte(2,20): error TS7016: Could not find a declaration file for \
                 module 'dep/src/Plain.svelte'. '{}' implicitly has an 'any' type.\n\
                 \nFound 1 error in 1 file.\n",
                typescript(&plain)
            )
        } else if component == typed {
            "src/Page.svelte(5,8): error TS2322: Type 'string' is not assignable to type \
             'number'.\n\nFound 1 error in 1 file.\n"
                .to_owned()
        } else {
            String::new()
        };
        assert_eq!(
            format!("{}{}", text(&output.stdout), text(&output.stderr)),
            expected.native(),
            "{options} {component}"
        );
    }
}

/// A script imports a component of a package in a project that has no component of its own. The
/// expected lines are svelte-check 4.8.2's.
#[test]
fn typecheck_finds_a_package_component_in_a_project_without_components() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    for (component, typed) in [
        (
            "<script>\n\tlet { n } = $props();\n</script>\n\n{n}\n",
            false,
        ),
        (
            "<script lang=\"ts\">\n\tlet { n }: { n: number } = $props();\n</script>\n\n{n}\n",
            true,
        ),
    ] {
        let project = Project::new(&[
            ("rsvelte.config.json", &config),
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[]},"include":["src"]}"#,
            ),
            (
                "src/use.ts",
                "import C from \"dep/C.svelte\";\nexport const c: string = C;\n",
            ),
            (
                "node_modules/dep/package.json",
                r#"{"name":"dep","type":"module"}"#,
            ),
            ("node_modules/dep/C.svelte", component),
        ]);
        let output = project.rsvelte(&["typecheck"]);
        let line = if typed {
            "src/use.ts(2,14): error TS2322: Type 'Component<$$ComponentProps, {}, \"\">' is not \
             assignable to type 'string'."
                .to_owned()
        } else {
            format!(
                "src/use.ts(1,15): error TS7016: Could not find a declaration file for module \
                 'dep/C.svelte'. '{}' implicitly has an 'any' type.",
                typescript(&project.0.join("node_modules/dep/C.svelte"))
            )
        };
        assert_eq!(
            format!("{}{}", text(&output.stdout), text(&output.stderr)),
            format!("{line}\n\nFound 1 error in 1 file.\n").native()
        );
    }
}

/// TypeScript never loads the package's JavaScript component, so it never reaches the TypeScript
/// component only that one imports, which is not checked. svelte-check 4.7.8 reports only the
/// TS7016.
#[test]
fn typecheck_does_not_check_what_only_an_untyped_package_component_imports() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("app/rsvelte.config.json", &config),
        (
            "app/tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true},"include":["src"]}"#,
        ),
        (
            "app/src/Page.svelte",
            "<script lang=\"ts\">\n\timport Outer from \"dep/src/Outer.svelte\";\n</script>\n\n\
             <Outer />\n",
        ),
        ("dep/package.json", r#"{"name":"dep","type":"module"}"#),
        (
            "dep/src/Outer.svelte",
            "<script>\n\timport Child from \"./Child.svelte\";\n</script>\n\n<Child />\n",
        ),
        (
            "dep/src/Child.svelte",
            "<script lang=\"ts\">\n\tconst x: number = \"s\";\n</script>\n\n{x}\n",
        ),
    ]);
    let app = project.0.join("app");
    std::fs::create_dir_all(app.join("node_modules")).expect("node_modules");
    link("../../dep", app.join("node_modules/dep"));
    let output = project.rsvelte_in("app", &["typecheck"]);
    let outer = project.0.join("dep/src/Outer.svelte");
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        format!(
            "src/Page.svelte(2,20): error TS7016: Could not find a declaration file for module \
             'dep/src/Outer.svelte'. '{}' implicitly has an 'any' type.\n\nFound 1 error in 1 \
             file.\n",
            typescript(&outer)
        )
        .native()
    );
}

/// At `maxNodeModuleJsDepth` 1, TypeScript loads the JavaScript component a package's page
/// imports, and not the one of another package that component imports, which is one level
/// deeper: that one is not checked. svelte-check 4.7.8 reports nothing.
#[test]
fn typecheck_does_not_check_a_javascript_component_beyond_the_node_module_javascript_depth() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("app/rsvelte.config.json", &config),
        (
            "app/tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true,"maxNodeModuleJsDepth":1},"include":["src"]}"#,
        ),
        (
            "app/src/Page.svelte",
            "<script lang=\"ts\">\n\timport Outer from \"dep/src/Outer.svelte\";\n</script>\n\n\
             <Outer />\n",
        ),
        ("dep/package.json", r#"{"name":"dep","type":"module"}"#),
        (
            "dep/src/Outer.svelte",
            "<script>\n\timport Inner from \"dep2/src/Inner.svelte\";\n</script>\n\n<Inner />\n",
        ),
        ("dep2/package.json", r#"{"name":"dep2","type":"module"}"#),
        (
            "dep2/src/Inner.svelte",
            "<script>\n\ttype T = number;\n</script>\n\n<p></p>\n",
        ),
    ]);
    for (at, target) in [
        ("app/node_modules", "../../dep"),
        ("dep/node_modules", "../../dep2"),
    ] {
        let modules = project.0.join(at);
        std::fs::create_dir_all(&modules).expect("node_modules");
        let name = if at.starts_with("app") { "dep" } else { "dep2" };
        link(target, modules.join(name));
    }
    let output = project.rsvelte_in("app", &["typecheck"]);
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        ""
    );
}

/// A package that ships `Icon.svelte.d.ts` beside its JavaScript component: an import that reaches
/// either file is typed, and neither is untyped JavaScript. The checker names the modules of both
/// files alike. svelte-check finds no module where an export names the component itself.
#[test]
fn typecheck_reads_a_package_component_by_the_declaration_its_import_reaches() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("rsvelte.config.json", &config),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true},"include":["src"]}"#,
        ),
        (
            "src/Page.svelte",
            "<script lang=\"ts\">\n\timport { size } from \"icons\";\n\
             \timport Component from \"icons/component\";\n\
             \tconst n: string = size;\n</script>\n\n{n}<Component size={1} />\n",
        ),
        (
            "node_modules/icons/package.json",
            r#"{"name":"icons","type":"module","exports":{".":{"types":"./dist/Icon.svelte.d.ts"},
"./component":"./dist/Icon.svelte"}}"#,
        ),
        (
            "node_modules/icons/dist/Icon.svelte",
            "<script>\n\tlet { size } = $props();\n</script>\n\n{size}\n",
        ),
        (
            "node_modules/icons/dist/Icon.svelte.d.ts",
            "import { SvelteComponent } from \"svelte\";\nexport declare const size: number;\n\
             export default class Icon extends SvelteComponent<{ size: string }> {}\n",
        ),
    ]);
    let output = project.rsvelte_in("", &["typecheck"]);
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        "src/Page.svelte(4,8): error TS2322: Type 'number' is not assignable to type 'string'.\n\
         src/Page.svelte(7,15): error TS2322: Type 'number' is not assignable to type \
         'string'.\n\nFound 2 errors in 1 file.\n"
            .native()
    );
}

/// An import of untyped JavaScript is `any`, whether the projection covers the component or not:
/// one with `export let` has only a stand-in. A package's component is no document of the run.
/// The expected lines are svelte-check 4.8.2's.
#[test]
fn typecheck_reads_an_untyped_import_as_any() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let module = "<script module>\n\texport const m = 1;\n</script>\n\n";
    let runes = "<script>\n\tlet { n } = $props();\n</script>\n\n{n}\n";
    let legacy = "<script>\n\texport let n;\n</script>\n\n{n}\n";
    let package = ("dep/C.svelte", "node_modules/dep/C.svelte");
    let local = ("./C.svelte", "src/C.svelte");
    let (named, named_legacy) = (format!("{module}{runes}"), format!("{module}{legacy}"));
    let cells = [
        ("", local, legacy),
        ("", package, legacy),
        ("", package, &named),
        ("", package, &named_legacy),
        ("", package, runes),
        (r#","allowJs":true"#, package, legacy),
        (r#","allowJs":true"#, package, runes),
    ];
    for (options, (specifier, file), component) in cells {
        let tsconfig = format!(
            r#"{{"compilerOptions":{{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[]{options}}},"include":["src"]}}"#
        );
        let uses = if component.starts_with(module) {
            "import { m } from \"./m\";\nexport const c: string = m;\n"
        } else {
            "import C from \"./m\";\nexport const c: string = C;\n"
        };
        let script = uses.replace("./m", specifier);
        let column = script.find('"').expect("a specifier") + 1;
        let project = Project::new(&[
            ("rsvelte.config.json", &config),
            ("tsconfig.json", &tsconfig),
            ("src/use.ts", &script),
            (
                "node_modules/dep/package.json",
                r#"{"name":"dep","type":"module"}"#,
            ),
            (file, component),
        ]);
        let output = project.rsvelte(&["typecheck"]);
        assert_eq!(
            format!("{}{}", text(&output.stdout), text(&output.stderr)),
            format!(
                "src/use.ts(1,{column}): error TS7016: Could not find a declaration file for module \
                 '{specifier}'. '{}' implicitly has an 'any' type.\n\nFound 1 error in 1 file.\n",
                typescript(&project.0.join(file))
            )
            .native(),
            "{options} {specifier} {component}"
        );
    }
}

/// A TypeScript component is typed whether or not JavaScript is, so its stand-in is no `any`.
#[test]
fn typecheck_keeps_the_type_of_a_typescript_stand_in() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("rsvelte.config.json", &config),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler","types":[]},
"include":["src"]}"#,
        ),
        (
            "src/use.ts",
            "import C from \"./C.svelte\";\nexport const c: string = C;\n",
        ),
        (
            "src/C.svelte",
            "<script lang=\"ts\">\n\texport let n: number;\n</script>\n\n{n}\n",
        ),
    ]);
    let output = project.rsvelte(&["typecheck"]);
    let stdout = text(&output.stdout);
    assert!(
        stdout.starts_with("src/use.ts(2,14): error TS2322"),
        "{stdout}"
    );
    assert!(stdout.ends_with("Found 1 error in 1 file.\n"), "{stdout}");
}
