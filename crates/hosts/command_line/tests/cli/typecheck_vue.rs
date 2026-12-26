//! `ts.check` over a script that imports a Vue component.

use rsvelte_test_harness::NodePackages;

use crate::typecheck::{Project, text};

/// What `ts.check/default` finds in `src/use.ts`, which assigns the default export of
/// `src/Comp.vue` (`component`) to a `string`, with `options` added to the tsconfig.
fn findings_of_an_import(component: &str, options: &str) -> serde_json::Value {
    let packages = NodePackages::locate();
    let (program, arguments) = packages.type_checker();
    let command: Vec<String> = std::iter::once(program.to_string_lossy().into_owned())
        .chain(arguments)
        .collect();
    let config = serde_json::json!({ "plugins": {
        "typescript.check": { "command": command },
        "vue.check": { "vue": packages.package("vue") },
    }});
    let tsconfig = format!(
        r#"{{"compilerOptions":{{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"noEmit":true{options}}},"include":["src"]}}"#
    );
    let project = Project::new(&[
        ("rsvelte.config.json", &config.to_string()),
        ("tsconfig.json", &tsconfig),
        ("src/Comp.vue", component),
        (
            "src/use.ts",
            "import Comp from \"./Comp.vue\";\nexport const c: string = Comp;\n",
        ),
    ]);
    let output = crate::rsvelte_dev(&project.0.0)
        .args([
            "run",
            "src/use.ts",
            "src/Comp.vue",
            "--task",
            "ts.check/default",
        ])
        .output()
        .expect("run rsvelte-dev");
    let stdout = text(&output.stdout);
    let section = stdout
        .split("// src/use.ts ts.check/default json\n")
        .nth(1)
        .and_then(|rest| rest.split("\n// ").next())
        .unwrap_or_else(|| {
            panic!(
                "no findings of src/use.ts: {stdout}{}",
                text(&output.stderr)
            )
        });
    serde_json::from_str(section).expect("findings are JSON")
}

/// vue-tsc 3.4.3 reads a TypeScript component as the `defineComponent` it exports.
#[test]
fn an_import_of_a_typescript_component_reads_its_default_export() {
    let component =
        "<script setup lang=\"ts\">\nconst a = 1;\n</script>\n\n<template>{{ a }}</template>\n";
    assert_eq!(
        findings_of_an_import(component, ""),
        serde_json::json!([{
            "code": 2322,
            "message": "Type 'DefineComponent<{}, {}, {}, {}, {}, ComponentOptionsMixin, \
                        ComponentOptionsMixin, {}, string, PublicProps, ToResolvedProps<{}, {}>, \
                        ... 8 more ..., any>' is not assignable to type 'string'.",
            "start": { "line": 1, "character": 13 },
            "end": { "line": 1, "character": 14 },
        }])
    );
}
