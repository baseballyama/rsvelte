//! The `SvelteKit` rules on a project on disk: what they read from the files around a document, as
//! `eslint-plugin-svelte` does.

use crate::Scratch;

struct Project(Scratch);

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        Self(Scratch::new(files))
    }

    /// The rules that report on `file`, linted from `directory` with `rules` on.
    fn rules(&self, directory: &str, file: &str, rules: &[&str]) -> Vec<String> {
        let options = format!(
            r#"{{"rules":{{{}}}}}"#,
            rules
                .iter()
                .map(|rule| format!(r#""svelte/{rule}":"error""#))
                .collect::<Vec<_>>()
                .join(",")
        );
        let output = crate::rsvelte_dev(self.0.join(directory))
            .args(["run", file, "--task", "svelte.lint/default"])
            .args(["--options", "svelte.lint", &options])
            .output()
            .expect("run CLI");
        let stdout = String::from_utf8(output.stdout).expect("UTF-8");
        // Exit code 1 means the rules found errors; 2 means the run did not happen.
        assert!(
            matches!(output.status.code(), Some(0 | 1)),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let start = stdout
            .find('{')
            .unwrap_or_else(|| panic!("no report: {stdout}"));
        let report: serde_json::Value =
            serde_json::from_str(&stdout[start..]).expect("the report is JSON");
        report["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .map(|finding| finding["rule"].as_str().expect("a rule").to_owned())
            .collect()
    }
}

impl Project {
    /// The rules that report on each of `files`, linted together in one run with `rule` on.
    fn rules_of_files(&self, files: &[&str], rule: &str) -> Vec<Vec<String>> {
        let options = format!(r#"{{"rules":{{"svelte/{rule}":"error"}}}}"#);
        let output = crate::rsvelte_dev(&self.0)
            .arg("run")
            .args(files)
            .args(["--task", "svelte.lint/default"])
            .args(["--options", "svelte.lint", &options])
            .output()
            .expect("run CLI");
        let stdout = String::from_utf8(output.stdout).expect("UTF-8");
        assert!(
            matches!(output.status.code(), Some(0 | 1)),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // Each file's report follows a `// <file> <task> lint.json` line.
        stdout
            .split("\n// ")
            .map(|report| {
                let start = report.find('{').expect("a report");
                let report: serde_json::Value =
                    serde_json::from_str(&report[start..]).expect("the report is JSON");
                report["findings"]
                    .as_array()
                    .expect("findings")
                    .iter()
                    .map(|finding| finding["rule"].as_str().expect("a rule").to_owned())
                    .collect()
            })
            .collect()
    }
}

const KIT_2: &str = r#"{"devDependencies":{"@sveltejs/kit":"^2.0.0"}}"#;
const PROP: &str = "<script>export let foo;</script>";
const VALID_PROPS: &str = "valid-prop-names-in-kit-pages";

#[test]
fn the_routes_directory_comes_from_svelte_config() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        (
            "svelte.config.js",
            "export default { kit: { files: { routes: 'src/pages' } } };",
        ),
        ("src/pages/x/+page.svelte", PROP),
        ("src/routes/x/+page.svelte", PROP),
    ]);
    assert_eq!(
        project.rules(".", "src/pages/x/+page.svelte", &[VALID_PROPS]),
        [format!("svelte/{VALID_PROPS}")]
    );
    assert_eq!(
        project.rules(".", "src/routes/x/+page.svelte", &[VALID_PROPS]),
        [""; 0]
    );
}

/// Files linted together in one run read the `svelte.config.js` around them, as one file does.
#[test]
fn files_run_together_read_svelte_config() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        (
            "svelte.config.js",
            "export default { kit: { files: { routes: 'src/pages' } } };",
        ),
        ("src/pages/x/+page.svelte", PROP),
        ("src/routes/x/+page.svelte", PROP),
    ]);
    assert_eq!(
        project.rules_of_files(
            &["src/pages/x/+page.svelte", "src/routes/x/+page.svelte"],
            VALID_PROPS
        ),
        [vec![format!("svelte/{VALID_PROPS}")], vec![]]
    );
}

/// A `kit.files` with code in it is dropped whole, so the routes are the default.
#[test]
fn files_with_code_in_them_leave_the_default_routes() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        (
            "svelte.config.js",
            "export default { kit: { files: { routes: 'src/pages', lib: process.env.LIB } } };",
        ),
        ("src/routes/+page.svelte", PROP),
    ]);
    assert_eq!(
        project.rules(".", "src/routes/+page.svelte", &[VALID_PROPS]),
        [format!("svelte/{VALID_PROPS}")]
    );
}

/// `ESLint` names a document by its absolute path, so an absolute argument is the same document.
#[test]
fn an_absolute_path_is_the_same_document() {
    let project = Project::new(&[("package.json", KIT_2), ("src/routes/+page.svelte", PROP)]);
    let absolute = project.0.join("src/routes/+page.svelte");
    let absolute = absolute.to_str().expect("UTF-8 path");
    assert_eq!(
        project.rules(".", absolute, &[VALID_PROPS]),
        [format!("svelte/{VALID_PROPS}")]
    );
    assert_eq!(
        project.rules("src", "routes/+page.svelte", &[VALID_PROPS]),
        [format!("svelte/{VALID_PROPS}")]
    );
}

/// The routes are under the nearest `package.json`'s directory, wherever the command runs.
#[test]
fn routes_start_at_the_nearest_package_json() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        ("apps/web/package.json", KIT_2),
        ("apps/web/src/routes/+page.svelte", PROP),
        ("apps/web/src/lib/+page.svelte", PROP),
        // Upstream compares text, so `src/routes2` is under `src/routes`.
        ("src/routes2/+page.svelte", PROP),
    ]);
    assert_eq!(
        project.rules(".", "apps/web/src/routes/+page.svelte", &[VALID_PROPS]),
        [format!("svelte/{VALID_PROPS}")]
    );
    assert_eq!(
        project.rules(".", "apps/web/src/lib/+page.svelte", &[VALID_PROPS]),
        [""; 0]
    );
    assert_eq!(
        project.rules("apps", "../src/routes2/+page.svelte", &[VALID_PROPS]),
        [format!("svelte/{VALID_PROPS}")]
    );
}

const NAVIGATION: &str = concat!(
    "<script>import { goto } from '$app/navigation'; goto('/x');</script>",
    "<a href=\"/y\">y</a>"
);
const NAVIGATION_RULES: &[&str] = &[
    "no-goto-without-base",
    "no-navigation-without-base",
    "no-navigation-without-resolve",
];

/// Outside a `SvelteKit` project, no file is a route file and no navigation rule runs.
#[test]
fn the_rules_need_sveltekit() {
    let project = Project::new(&[
        ("package.json", r#"{"devDependencies":{"svelte":"^5.0.0"}}"#),
        ("src/routes/+page.svelte", PROP),
        ("src/lib/Link.svelte", NAVIGATION),
    ]);
    assert_eq!(
        project.rules(".", "src/routes/+page.svelte", &[VALID_PROPS]),
        [""; 0]
    );
    assert_eq!(
        project.rules(".", "src/lib/Link.svelte", NAVIGATION_RULES),
        [""; 0]
    );
}

/// Upstream runs only `no-navigation-without-resolve` in a `SvelteKit` 3 project.
#[test]
fn only_resolve_is_checked_in_sveltekit_3() {
    let project = Project::new(&[
        (
            "package.json",
            r#"{"devDependencies":{"@sveltejs/kit":"^3.0.0"}}"#,
        ),
        ("src/lib/Link.svelte", NAVIGATION),
    ]);
    assert_eq!(
        project.rules(".", "src/lib/Link.svelte", NAVIGATION_RULES),
        [
            "svelte/no-navigation-without-resolve",
            "svelte/no-navigation-without-resolve"
        ]
    );
    let project = Project::new(&[("package.json", KIT_2), ("src/lib/Link.svelte", NAVIGATION)]);
    assert_eq!(
        project
            .rules(".", "src/lib/Link.svelte", NAVIGATION_RULES)
            .len(),
        5
    );
}

/// `svelte-eslint-parser` gives `href=""` no value, and upstream checks no link without one.
#[test]
fn an_empty_link_is_not_checked() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        (
            "src/lib/Link.svelte",
            "<a href=\"\">a</a><a href=''>b</a><a href>c</a>",
        ),
    ]);
    assert_eq!(
        project.rules(".", "src/lib/Link.svelte", NAVIGATION_RULES),
        [""; 0]
    );
}

/// `goto` reaches a call through a variable it is assigned to after the declaration.
#[test]
fn a_navigation_assigned_to_a_variable_is_followed() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        (
            "src/lib/Go.svelte",
            "<script>import { goto } from '$app/navigation'; let h; h = goto; h('/y');</script>",
        ),
    ]);
    assert_eq!(
        project.rules(".", "src/lib/Go.svelte", NAVIGATION_RULES),
        [
            "svelte/no-goto-without-base",
            "svelte/no-navigation-without-base",
            "svelte/no-navigation-without-resolve"
        ]
    );
}

/// A name destructured from the namespace of `$app/paths` is that name: upstream reports
/// `goto(base + "/x")` here, though it allows it after `import { base }`.
#[test]
fn a_path_destructured_from_the_namespace_is_followed() {
    let project = Project::new(&[
        ("package.json", KIT_2),
        (
            "src/lib/Go.svelte",
            concat!(
                "<script>import * as p from '$app/paths'; import { goto } from '$app/navigation';",
                " const { base, resolve } = p; goto(base + '/x'); goto(resolve('/y'));</script>"
            ),
        ),
    ]);
    assert_eq!(
        project.rules(".", "src/lib/Go.svelte", NAVIGATION_RULES),
        [
            "svelte/no-navigation-without-resolve",
            "svelte/no-goto-without-base",
            "svelte/no-navigation-without-base"
        ]
    );
}

/// The rules of `file` in a Kit 2 project, with `rules` on.
fn kit_2(file: &str, source: &str, rules: &[&str]) -> Vec<String> {
    Project::new(&[("package.json", KIT_2), (file, source)]).rules(".", file, rules)
}

const RESOLVE: &[&str] = &["no-navigation-without-resolve"];

/// Upstream allows `asset()` imported by name but reports it through a namespace.
#[test]
fn asset_through_the_namespace_is_resolved() {
    let source = concat!(
        "<script>import * as p from '$app/paths'; import { goto } from '$app/navigation';",
        " goto(p.asset('/x'));</script><a href={p.asset('/y')}>y</a>"
    );
    assert_eq!(kit_2("src/lib/A.svelte", source, RESOLVE), [""; 0]);
}

/// Upstream allows `resolve as alias` but reports `const r = resolve; r(...)`.
#[test]
fn resolve_through_a_constant_is_resolved() {
    let source = concat!(
        "<script>import { resolve } from '$app/paths'; import { goto } from '$app/navigation';",
        " const r = resolve; goto(r('/x'));</script>"
    );
    assert_eq!(kit_2("src/lib/A.svelte", source, RESOLVE), [""; 0]);
}

/// Upstream reads only `context="module"`, so it misses `load` in `<script module>` of
/// `+error.svelte`.
#[test]
fn load_in_a_module_script_of_an_error_page_is_reported() {
    let source = "<script module>export const load = () => 1;</script>";
    assert_eq!(
        kit_2(
            "src/routes/+error.svelte",
            source,
            &["no-export-load-in-svelte-module-in-kit-pages"]
        ),
        ["svelte/no-export-load-in-svelte-module-in-kit-pages"]
    );
}

/// A computed key names no prop that the rule can check; upstream reports it.
#[test]
fn a_computed_prop_name_is_not_reported() {
    let source = "<script>const k = 'data'; let { [k]: c } = $props();</script>";
    assert_eq!(
        kit_2("src/routes/+page.svelte", source, &[VALID_PROPS]),
        [""; 0]
    );
}

/// Upstream's `no-goto-without-base` throws on a namespace's `base`.
#[test]
fn base_through_the_namespace_prefixes_a_url() {
    let source = concat!(
        "<script>import * as p from '$app/paths'; import { goto } from '$app/navigation';",
        " goto(p.base + '/x');</script>"
    );
    assert_eq!(
        kit_2("src/lib/A.svelte", source, &["no-goto-without-base"]),
        [""; 0]
    );
}

/// Upstream's `no-navigation-without-resolve` throws on `rel` without a value; it names no
/// external link.
#[test]
fn rel_without_a_value_is_not_external() {
    assert_eq!(
        kit_2("src/lib/A.svelte", "<a href=\"/x\" rel>a</a>", RESOLVE),
        ["svelte/no-navigation-without-resolve"]
    );
}

/// A link to `module`'s `name()`, which the rule accepts when the module declares it returns
/// `ResolvedPathname`.
fn link_to(module: &str, name: &str) -> String {
    format!(
        "<script lang=\"ts\">\n\timport {{ {name} }} from '{module}';\n</script>\n\n\
         <a href={{{name}()}}>x</a>\n"
    )
}

/// The rule reads the type a module the document imports declares, found as TypeScript finds it:
/// through the `paths` that `SvelteKit`'s generated `tsconfig.json` gives, through the package's
/// `imports`, and by a `.js` name of a `.ts` file.
#[test]
fn a_link_to_a_value_an_imported_module_declares_resolved_is_accepted() {
    let module = concat!(
        "import type { ResolvedPathname } from '$app/types';\n",
        "import { resolve } from '$app/paths';\n",
        "export function home(): ResolvedPathname { return resolve('/'); }\n",
        "export const settings = (): ResolvedPathname => resolve('/settings');\n",
        "export function plain(): string { return '/'; }\n",
    );
    let project = Project::new(&[
        (
            "package.json",
            concat!(
                r##"{"imports":{"#lib/*":"./src/lib/*"},"##,
                r#""devDependencies":{"@sveltejs/kit":"^2.0.0"}}"#,
            ),
        ),
        (
            ".svelte-kit/tsconfig.json",
            r#"{"compilerOptions":{"paths":{"$lib":["../src/lib"],"$lib/*":["../src/lib/*"]}},
                "include":["../src/**/*.ts","../src/**/*.svelte"]}"#,
        ),
        (
            "tsconfig.json",
            r#"{"extends":"./.svelte-kit/tsconfig.json"}"#,
        ),
        ("src/lib/paths.ts", module),
        ("src/routes/a/+page.svelte", &link_to("$lib/paths", "home")),
        (
            "src/routes/b/+page.svelte",
            &link_to("#lib/paths.ts", "settings"),
        ),
        (
            "src/routes/c/+page.svelte",
            &link_to("../../lib/paths.js", "home"),
        ),
        ("src/routes/d/+page.svelte", &link_to("$lib/paths", "plain")),
        (
            "src/routes/e/+page.svelte",
            &link_to("$lib/missing", "home"),
        ),
    ]);
    let rules = project.rules_of_files(
        &[
            "src/routes/a/+page.svelte",
            "src/routes/b/+page.svelte",
            "src/routes/c/+page.svelte",
            "src/routes/d/+page.svelte",
            "src/routes/e/+page.svelte",
        ],
        RESOLVE[0],
    );
    let reported = vec!["svelte/no-navigation-without-resolve".to_owned()];
    assert_eq!(rules, [vec![], vec![], vec![], reported.clone(), reported]);
}
