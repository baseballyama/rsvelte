//! The `experimental.customRenderer` option of the compiler, the linter and the type checker.

use crate::Scratch;
use crate::typecheck::Native;
use crate::typecheck_events::check;

/// What `task` prints for the component of `files`.
fn run(task: &str, files: &[(&str, &str)]) -> String {
    let project = Scratch::new(files);
    let output = crate::rsvelte_dev(&project)
        .args(["run", "Input.svelte", "--task", task])
        .output()
        .expect("run CLI");
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn compile_gives_a_component_the_renderer_of_the_option() {
    let compile = |renderer: &str| {
        let options = format!(r#"{{"experimental": {{"customRenderer": {renderer}}}}}"#);
        let configuration = format!(r#"{{"plugins": {{"svelte.compile": {options}}}}}"#);
        run(
            "svelte.compile/client",
            &[
                ("Input.svelte", "<Mesh size={1} />\n"),
                ("rsvelte.config.json", &configuration),
            ],
        )
    };
    let module = compile(r#""three""#);
    assert!(
        module.contains("import $renderer from") && module.contains("$.push_renderer($renderer)"),
        "{module}"
    );
    let enabled = compile("true");
    assert!(enabled.contains("$.push_renderer(null)"), "{enabled}");
    let relative = compile(r#""./three.js""#);
    assert!(relative.contains("cannot be a relative path"), "{relative}");
    let refused = compile("false");
    assert!(
        refused.contains("`experimental.customRenderer` is true or a module"),
        "{refused}"
    );
}

/// `<svelte:options customRenderer>` needs the option, and its component is no HTML.
#[test]
fn lint_checks_a_component_for_the_renderer_of_svelte_config() {
    let lint = |config: &str| {
        run(
            "svelte.lint/default",
            &[
                (
                    "Input.svelte",
                    "<svelte:options customRenderer=\"three\" />\n<img src=\"a.png\">\n",
                ),
                (
                    "rsvelte.config.json",
                    r#"{"plugins": {"svelte.lint": {"rules": {"svelte/valid-compile": "error"}}}}"#,
                ),
                ("svelte.config.js", config),
            ],
        )
    };
    let without = lint("export default {};");
    assert!(
        without.contains("svelte_options_customrenderer_disabled"),
        "{without}"
    );
    let with =
        lint("export default { compilerOptions: { experimental: { customRenderer: true } } };");
    assert!(with.contains("\"findings\": []"), "{with}");
}

/// `experimental.customRenderer` decides what a component may hold: svelte-check 4.7.8 reports
/// these lines.
#[test]
fn typecheck_checks_a_component_for_the_renderer_of_svelte_config() {
    let files = |renderer: &str| {
        check(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"types":[],"skipLibCheck":true},
"include":["src"]}"#,
            ),
            (
                "svelte.config.js",
                &format!(
                    "export default {{ compilerOptions: {{ experimental: {{ customRenderer: \
                     {renderer} }} }} }};\n"
                ),
            ),
            (
                "src/Dom.svelte",
                "<svelte:options customRenderer={null} />\n<img src=\"a.png\">\n",
            ),
            ("src/Scene.svelte", "<img src=\"a.png\">\n{@html 'a'}\n"),
        ])
    };
    let missing_alt = "src/Dom.svelte(2,1): warning a11y_missing_attribute: `<img>` element should \
                       have an alt attribute\nhttps://svelte.dev/e/a11y_missing_attribute\n";
    assert_eq!(
        files("'three'"),
        format!(
            "{missing_alt}src/Scene.svelte(2,1): error incompatible_with_custom_renderer: `@html` \
             is not compatible with `customRenderer`\n\
             https://svelte.dev/e/incompatible_with_custom_renderer\n\nFound 1 error in 1 file.\n"
        )
        .native(),
    );
    let relative = files("'./three.js'");
    assert_eq!(
        relative
            .matches(
                "error options_invalid_value: Invalid compiler option: experimental.customRenderer"
            )
            .count(),
        2,
        "{relative}"
    );
}
