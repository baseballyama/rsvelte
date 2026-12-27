//! `rsvelte typecheck` of an import TypeScript reads as untyped where an ambient module's pattern,
//! such as `declare module '*.svelte'`, matches its specifier: TypeScript reads that module
//! instead of reporting TS7016.

use crate::typecheck::{Native, text, typescript};
use crate::typecheck_linked_packages::linked;

const ENV: &str = "declare module '*.svelte' {\n  import type { Component } from 'svelte';\n  \
                   const component: Component;\n  export default component;\n}\n";
/// A component with a prop, which TypeScript does not load.
const PROPS: &str = "<script>\n\tlet { n } = $props();\n</script>\n\n{n}\n";
const ICON: &str = "<svg width=\"16\" height=\"16\"></svg>\n";

/// Components without `<script>` read as untyped JavaScript: one of the project, and one of a
/// linked package that its barrel `.ts`, a component of its own and the package's name import.
/// The pattern makes every import quiet; without it each one reports TS7016. The expected lines
/// are svelte-check 4.7.8's.
#[test]
fn typecheck_reads_an_untyped_import_as_the_ambient_module_its_specifier_matches() {
    let typecheck = |env: Option<&str>| {
        let mut files = vec![
            (
                "app/src/App.svelte",
                "<script lang=\"ts\">\n  import { Wrapper, Icon } from 'dep/components';\n  \
                 import Direct from 'dep/Icon.svelte';\n  import Local from './Local.svelte';\n\
                 </script>\n\n<Wrapper /><Icon /><Direct /><Local />\n",
            ),
            ("app/src/Local.svelte", ICON),
            (
                "dep/package.json",
                r#"{"name":"dep","type":"module","exports":{
"./components":{"types":"./src/index.ts","svelte":"./src/index.ts"},
"./Icon.svelte":{"svelte":"./src/Icon.svelte","default":"./src/Icon.svelte"}},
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
        ];
        files.extend(env.map(|env| ("app/src/env.d.ts", env)));
        let project = linked(r#","types":["svelte"]"#, &files);
        let output = project.rsvelte_in("app", &["typecheck"]);
        let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
        (output.status.code(), report, project)
    };
    let (code, report, _project) = typecheck(Some(ENV));
    assert_eq!((code, report), (Some(0), String::new()));
    let (code, report, project) = typecheck(None);
    let untyped = |specifier: &str, file: &str| {
        format!(
            "error TS7016: Could not find a declaration file for module '{specifier}'. '{}' \
             implicitly has an 'any' type.",
            typescript(&project.0.join(file))
        )
    };
    let icon = "dep/src/Icon.svelte";
    assert_eq!(
        (code, report),
        (
            Some(1),
            format!(
                "../dep/src/Wrapper.svelte(2,20): {}\n\
                 ../dep/src/index.ts(2,33): {}\n\
                 src/App.svelte(3,22): {}\n\
                 src/App.svelte(4,21): {}\n\
                 \nFound 4 errors in 3 files.\n",
                untyped("./Icon.svelte", icon),
                untyped("./Icon.svelte", icon),
                untyped("dep/Icon.svelte", icon),
                untyped("./Local.svelte", "app/src/Local.svelte"),
            )
            .native()
        )
    );
}

/// The import has the type the project declares, in a script and in a component, with
/// `noImplicitAny` and without; one no pattern matches stays `any`. The expected lines are
/// svelte-check 4.8.2's.
#[test]
fn typecheck_gives_an_untyped_import_the_type_of_its_ambient_module() {
    let typecheck = |options: &str, pattern: &str| {
        let env = format!(
            "declare module '{pattern}' {{\n  import type {{ Component }} from 'svelte';\n  \
             const component: Component<{{ n: number }}>;\n  export default component;\n}}\n"
        );
        let files = [
            ("app/src/env.d.ts", env.as_str()),
            (
                "app/src/use.ts",
                "import C, { m } from '../lib/C.svelte';\nexport const c: string = C;\n\
                 export { m };\n",
            ),
            (
                "app/src/P.svelte",
                "<script lang=\"ts\">\n  import C from '../lib/C.svelte';\n</script>\n\n\
                 <C zz={1} />\n",
            ),
            ("app/lib/C.svelte", PROPS),
            ("dep/package.json", r#"{"name":"dep"}"#),
        ];
        let project = linked(options, &files);
        text(&project.rsvelte_in("app", &["typecheck"]).stdout)
    };
    for options in ["", r#","noImplicitAny":false"#] {
        let report = typecheck(options, "*.svelte");
        for line in ["P.svelte(5,4)", "use.ts(1,13)", "use.ts(2,14)"] {
            assert!(report.contains(line), "{options} {line}: {report}");
        }
        assert!(
            report.contains("Found 3 errors in 2 files."),
            "{options}: {report}"
        );
    }
    let report = typecheck(r#","noImplicitAny":false"#, "*.svelte.md");
    assert!(!report.contains("error"), "{report}");
}

/// svelte-check blanks the svelte package's `declare module '*.svelte'` in a project without a
/// component too, so an import of a component that does not exist is TS2307 there as well.
/// svelte-check 4.7.8 reports this line.
#[test]
fn typecheck_reports_a_missing_component_in_a_project_without_components() {
    let report = crate::typecheck_events::check(&[(
        "src/a.ts",
        "import type { Component } from 'svelte';\nimport Missing from './Missing.svelte';\n\
         export const m: Component = Missing;\n",
    )]);
    assert_eq!(
        report,
        "src/a.ts(2,21): error TS2307: Cannot find module './Missing.svelte' or its corresponding \
         type declarations.\n\nFound 1 error in 1 file.\n"
            .native()
    );
}

/// Every reference to one component reads the same module: an import of a script, one of the
/// markup, and one of a package's declarations. svelte-check 4.8.2 reports only the last line of
/// `use.ts`.
#[test]
fn typecheck_gives_every_reference_to_an_untyped_component_one_module() {
    let project = linked(
        "",
        &[
            ("app/src/env.d.ts", ENV),
            (
                "app/src/P.svelte",
                "<script lang=\"ts\">\n  let load: () => Promise<typeof import('dep/C.svelte')> =\n\
                 () => import('dep/C.svelte');\n</script>\n\n\
                 <button onclick={() => (load = () => import('dep/C.svelte'))}>{load}</button>\n",
            ),
            (
                "app/src/use.ts",
                "import { take } from 'dep';\ntake(() => import('dep/C.svelte'));\n\
                 take(() => import('dep'));\n",
            ),
            ("dep/package.json", r#"{"name":"dep","types":"index.d.ts"}"#),
            (
                "dep/index.d.ts",
                "export declare function take(\n  \
                 load: () => Promise<typeof import('./C.svelte')>,\n): void;\n",
            ),
            ("dep/C.svelte", PROPS),
        ],
    );
    let report = text(&project.rsvelte_in("app", &["typecheck"]).stdout);
    assert!(
        report.starts_with(&"src/use.ts(3,12): error TS2322".native()),
        "{report}"
    );
    assert!(report.contains("Found 1 error in 1 file."), "{report}");
}

/// A module that augments the component adds to what the ambient module declares, as in
/// svelte-check 4.8.2.
#[test]
fn typecheck_adds_an_augmentation_to_the_ambient_module_of_an_untyped_component() {
    let project = linked(
        "",
        &[
            ("app/src/env.d.ts", ENV),
            (
                "app/src/use.ts",
                "import C, { extra } from '../lib/C.svelte';\nexport const c: string = C;\n\
                 export const x: string = extra;\ndeclare module '../lib/C.svelte' {\n  \
                 export const extra: number;\n}\n",
            ),
            ("app/lib/C.svelte", PROPS),
            ("dep/package.json", r#"{"name":"dep"}"#),
        ],
    );
    let report = text(&project.rsvelte_in("app", &["typecheck"]).stdout);
    for line in ["use.ts(2,14): error TS2322", "use.ts(3,14): error TS2322"] {
        assert!(report.contains(line), "{line}: {report}");
    }
    assert!(report.contains("Found 2 errors in 1 file."), "{report}");
}
