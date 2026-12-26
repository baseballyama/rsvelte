//! `rsvelte typecheck` in a project whose tsconfig names a content mapper for another tool, as
//! svelte-check on TypeScript 7.1 needs `@sveltejs/ts-content-mapper`.

use crate::typecheck::{Native, Project, text, typecheck_config};

const MAPPERS: &str = r#""contentMappers":[{"package":"other-mapper"}]"#;
const OPTIONS: &str = r#""compilerOptions":{"strict":true,"noEmit":true,"target":"es2022",
"module":"esnext","moduleResolution":"bundler","types":[]},"include":["${configDir}/src"]"#;

/// Checks a component and an untyped import with the tsconfig `own`, beside `tsconfig.base.json`
/// as `base`, and expects their findings, and that the other tool's mapper never runs: it would
/// project every component a second time.
fn check(base: &str, own: &str) {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("rsvelte.config.json", &config),
        ("tsconfig.base.json", base),
        ("tsconfig.json", own),
        (
            "src/App.svelte",
            "<script lang=\"ts\">\n\timport Plain from \"./Plain.svelte\";\n\
             \tconst n: number = \"x\";\n</script>\n\n{n}<Plain />\n",
        ),
        ("src/Plain.svelte", "<p>plain</p>\n"),
        (
            "node_modules/other-mapper/package.json",
            r#"{"name":"other-mapper","version":"1.0.0","typescript":{"contentMapper":{
"exec":["node","mapper.cjs"],"extensions":[".svelte"]}}}"#,
        ),
        (
            "node_modules/other-mapper/mapper.cjs",
            "require('node:fs').writeFileSync(__dirname + '/ran', '');\n",
        ),
    ]);
    let output = project.rsvelte_in("", &["typecheck"]);
    let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
    assert!(
        report.contains(
            &"src/App.svelte(3,8): error TS2322: Type 'string' is not assignable to type \
              'number'.\n"
                .native()
        ),
        "{report}"
    );
    assert!(
        !project.0.join("node_modules/other-mapper/ran").exists(),
        "the other mapper ran: {report}"
    );
}

#[test]
fn typecheck_does_not_run_the_content_mapper_of_the_tsconfig() {
    check("{}", &format!("{{{MAPPERS},{OPTIONS}}}"));
}

#[test]
fn typecheck_does_not_run_a_content_mapper_the_tsconfig_inherits() {
    check(
        &format!("{{{MAPPERS},{OPTIONS}}}"),
        r#"{"extends":"./tsconfig.base.json"}"#,
    );
}
