//! `rsvelte typecheck` of a component's `generics` list, which svelte2tsx copies into the render
//! function's type parameters.

use rsvelte_test_harness::NodePackages;

use crate::typecheck::{Native, Project, link, text, typecheck_config};

/// svelte2tsx's ignore start keeps a `generics` list that begins with `/` from reading as `</`,
/// a closing tag, in its `.tsx` code. With a list that comments out the rest of its line, the
/// script's own code follows the type parameters; these four lines are svelte-check 4.7.8's.
#[test]
fn typecheck_reads_a_javascript_generics_list_after_the_ignore_start() {
    let config = typecheck_config(&rsvelte_test_harness::svelte_content_mapper());
    let output = Project::new(&[
        ("rsvelte.config.json", config.as_str()),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true,"checkJs":true},"include":["src"]}"#,
        ),
        (
            "src/C.svelte",
            "<script generics=\"// x\">\n  /** @type {{ n: number }} */\n  let { n } = $props();\n\
             </script>\n<p>{n}</p>\n",
        ),
    ])
    .rsvelte(&["typecheck"]);
    let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
    let lines: Vec<&str> = report.lines().collect();
    for oracle in [
        "src/C.svelte(3,7): error TS1005: '>' expected.",
        "src/C.svelte(3,13): error TS2809: Declaration or statement expected. This '=' follows a \
         block of statements, so if you intended to write a destructuring assignment, you might \
         need to wrap the whole assignment in parentheses.",
        "src/C.svelte(3,9): error TS2304: Cannot find name 'n'.",
        "src/C.svelte(5,5): error TS2304: Cannot find name 'n'.",
    ] {
        let oracle = oracle.native();
        assert!(
            lines.contains(&oracle.as_str()),
            "{oracle} missing from:\n{report}"
        );
    }
    // Without the ignore start, TypeScript reads `</` and then a regular expression.
    for text in ["TS1161", "TS2363", "Unterminated regular expression"] {
        assert!(!report.contains(text), "{text} in:\n{report}");
    }
}

/// svelte2tsx writes a JavaScript component's `generics` list and its `>` between its ignore
/// comments, and svelte-check hides a finding that starts there: one at the list's `>` is hidden
/// and one at the `(` after it is shown, though both map to the closing quote. The ignore end also
/// closes a comment the list leaves open. The expected lines are svelte-check 4.7.8's.
#[test]
fn typecheck_hides_what_starts_in_the_ignored_generics_of_a_javascript_component() {
    let config = typecheck_config(&rsvelte_test_harness::svelte_content_mapper());
    let lists = [
        "T extends (",
        "T>U",
        "T extends string /* x",
        "T extends",
        "T extends string",
        "T,",
        "",
    ];
    let components: Vec<(String, String)> = (lists.iter().enumerate())
        .map(|(i, list)| {
            (
                format!("src/C{}.svelte", i + 1),
                format!(
                    "<script generics=\"{list}\">\n  /** @type {{{{ n: number }}}} */\n  \
                     let {{ n }} = $props();\n</script>\n<p>{{n}}</p>\n"
                ),
            )
        })
        .collect();
    let mut files = vec![
        ("rsvelte.config.json", config.as_str()),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true,"checkJs":true},"include":["src"]}"#,
        ),
    ];
    files.extend(
        components
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    let output = Project::new(&files).rsvelte(&["typecheck"]);
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        "src/C1.svelte(1,30): error TS1109: Expression expected.\n\
         src/C1.svelte(1,30): error TS1005: ')' expected.\n\
         src/C2.svelte(1,22): error TS1109: Expression expected.\n\
         src/C2.svelte(1,22): error TS1005: ';' expected.\n\
         src/C2.svelte(1,2): error TS7010: '$$render', which lacks return-type annotation, \
         implicitly has an 'any' return type.\n\
         src/C3.svelte(1,40): error TS1005: '>' expected.\n\
         \nFound 6 errors in 3 files.\n"
            .native()
    );
}

/// A `generics` list that does not parse is copied into the render function's type parameters,
/// where it closes the function early. svelte-check 4.7.8 drops what TypeScript finds in the code
/// with no source after it, and types the component by its helper's constraints, so it reports
/// nothing here, in JavaScript and in TypeScript.
#[test]
fn typecheck_reads_a_generics_list_that_closes_the_render_function() {
    let list = "generics=\"T extends string>() {}; function q<U\"";
    let javascript = format!(
        "<script {list}>\n\t/** @type {{{{ n: number }}}} */\n\tlet {{ n }} = $props();\n\
         </script>\n<p>{{n}}</p>\n"
    );
    let typescript = format!(
        "<script lang=\"ts\" {list}>\n\tlet {{ n }}: {{ n: number }} = $props();\n</script>\n\
         <p>{{n}}</p>\n"
    );
    let project = Project::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"types":[],"allowJs":true,"checkJs":true},"include":["src"]}"#,
        ),
        ("src/Js.svelte", &javascript),
        ("src/Ts.svelte", &typescript),
        (
            "src/Use.svelte",
            "<script lang=\"ts\">\n\timport Js from \"./Js.svelte\";\n\
             \timport Ts from \"./Ts.svelte\";\n</script>\n<Js n={1} />\n<Ts n={1} />\n",
        ),
    ]);
    std::fs::create_dir_all(project.0.join("node_modules")).expect("node_modules");
    link(
        NodePackages::locate().package("svelte"),
        project.0.join("node_modules/svelte"),
    );
    let config = typecheck_config(&rsvelte_test_harness::svelte_content_mapper());
    std::fs::write(project.0.join("rsvelte.config.json"), config).expect("config");
    let output = project.rsvelte(&["typecheck"]);
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        ""
    );
}

/// A class component whose constructor is generic infers its generics from the props, as in
/// svelte2tsx's `new $$_C({ target, props })`, alone or beside a call signature as
/// `@tanstack/svelte-form`'s `form.Field` declares one. svelte-check 4.7.8 reports nothing here.
#[test]
fn typecheck_infers_a_generic_class_component_from_its_props() {
    let types = "import type { ComponentConstructorOptions, Snippet, SvelteComponent } \
        from 'svelte';\n\
        type Props<T> = { items: T[]; children: Snippet<[T]> };\n\
        type Class = new <T>(options: ComponentConstructorOptions<Props<T>>) => SvelteComponent;\n\
        export declare const ui: {\n\
        \tClass: Class;\n\
        \tFnAndClass: (<T>(internals: any, props: Props<T>) => {}) & Class;\n\
        };\n";
    let component = |name: &str| {
        format!(
            "<script lang=\"ts\">\n\timport {{ ui }} from './types';\n</script>\n\n\
             <ui.{name} items={{[1, 2]}}>\n\t{{#snippet children(item)}}\n\
             \t\t{{item.toFixed(1)}}\n\t{{/snippet}}\n</ui.{name}>\n"
        )
    };
    let output = crate::typecheck_events::check(&[
        ("src/types.ts", types),
        ("src/Class.svelte", &component("Class")),
        ("src/FnAndClass.svelte", &component("FnAndClass")),
    ]);
    assert_eq!(output, "");
}
