//! `rsvelte typecheck` of a component's `generics` list, which svelte2tsx copies into the render
//! function's type parameters.

use rsvelte_test_harness::NodePackages;

use crate::typecheck::{Native, Project, link, text, typecheck_config};
use crate::typecheck_events::check;

/// svelte2tsx's ignore start keeps a `generics` list that begins with `/` from reading as `</`,
/// a closing tag, in its `.tsx` code. With a list that comments out the rest of its line, the
/// script's own code follows the type parameters; these four lines are svelte-check 4.7.8's.
#[test]
fn typecheck_reads_a_javascript_generics_list_after_the_ignore_start() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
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
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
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
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    std::fs::write(project.0.join("rsvelte.config.json"), config).expect("config");
    let output = project.rsvelte(&["typecheck"]);
    assert_eq!(
        format!("{}{}", text(&output.stdout), text(&output.stderr)),
        ""
    );
}

/// A conditional type that reads a component's constructor, as `@testing-library/svelte`'s
/// `render` does, infers a generic component's props from the instance it constructs, which is
/// svelte2tsx's: a `SvelteComponent` with the component's bindings and exports. svelte-check 4.8.1
/// reports these lines.
#[test]
fn typecheck_infers_a_generic_component_from_the_instance_it_constructs() {
    let generic = "<script lang=\"ts\" generics=\"T\">\n\tlet { rows, pick, value = $bindable() }: \
        { rows: T[]; pick: (row: T) => T; value?: T } = $props();\n\
        \texport function first(): T { return pick(rows[0]); }\n</script>\n{value}\n";
    let uses = "import type { Component, ComponentProps, SvelteComponent } from 'svelte';\n\
        import Generic from './Generic.svelte';\n\
        type ComponentType<C> = C extends SvelteComponent ? new (...args: any[]) => C : C;\n\
        declare function render<C extends Component<any> | SvelteComponent<any>>(\n\
        \tcomponent: ComponentType<C>, props: ComponentProps<C>): void;\n\
        render(Generic, { rows: [1], pick: (row) => row });\n\
        render(Generic, { rows: 1, pick: (row) => row });\n\
        const target = {} as HTMLElement;\n\
        const props = { rows: [1], pick: (row: number) => row };\n\
        const made = new Generic({ target, props, intro: true });\n\
        export const component: SvelteComponent = made;\n\
        export const instance: number = made;\n";
    let report = check(&[("src/Generic.svelte", generic), ("src/uses.ts", uses)]);
    assert_eq!(
        report,
        "src/uses.ts(7,19): error TS2322: Type 'number' is not assignable to type 'unknown[]'.\n\
         src/uses.ts(12,14): error TS2322: Type 'SvelteComponent<$$ComponentProps, {}, {}> & \
         { $$bindings?: \"value\" | undefined; } & { first: () => number; }' is not assignable to \
         type 'number'.\n\nFound 2 errors in 1 file.\n"
            .native()
    );
}
