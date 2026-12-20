//! What an import reads of a component svelte2tsx rejects.

use crate::typecheck::Native;
use crate::typecheck_events::check;

/// svelte-check reads such a component as its instance script, else its module script, which it
/// finds without Svelte's parse. svelte-check 4.7.8 reports these errors.
#[test]
fn typecheck_reads_a_rejected_component_as_its_script() {
    let tsconfig = (
        "tsconfig.json",
        r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"allowJs":true},"include":["src"]}"#,
    );
    let report = check(&[
        tsconfig,
        (
            "src/A.svelte",
            "<script lang=\"ts\">\n\tlet { v }: { v?: number } = $props();\n\texport const y = \
             1;\n</script>\n\n<div {\n",
        ),
        (
            "src/B.svelte",
            "<script module lang=\"ts\">\n\texport const m = 1;\n</script>\n\n{v +}\n",
        ),
        (
            "src/C.svelte",
            "<script>\n\t// é 😀\n\texport const y = 1;\n</script>\n\n{v +}\n",
        ),
        (
            "src/P.svelte",
            "<script lang=\"ts\">\n\timport A, { y } from \"./A.svelte\";\n\timport B, { m } from \
             \"./B.svelte\";\n\timport C, { y as z } from \"./C.svelte\";\n\tconst s: string = \
             y;\n\tconst t: string = m;\n\tconst u: string = z;\n</script>\n\n<A /><B /><C \
             />{s}{t}{u}\n",
        ),
    ]);
    let root = report
        .split("Module '\"")
        .nth(1)
        .and_then(|rest| rest.split("src/A.svelte").next())
        .unwrap_or_else(|| panic!("{report}"));
    let no_default = |line: u32, name: &str| {
        format!(
            "src/P.svelte({line},9): error TS1192: Module '\"{root}src/{name}.svelte\"' has no \
             default export.\n"
        )
    };
    let number = |line: u32| {
        format!(
            "src/P.svelte({line},8): error TS2322: Type 'number' is not assignable to type \
             'string'.\n"
        )
    };
    let expected = [
        no_default(2, "A"),
        no_default(3, "B"),
        no_default(4, "C"),
        number(5),
        number(6),
        number(7),
    ]
    .concat();
    assert!(report.contains(&expected.native()), "{report}");
}

/// Such a script that neither imports nor exports, top-level `await` or not, is a global script in
/// svelte-check, whose names every file reads, here an empty file: an import of the component
/// reports TS2306 in both, and a read of its name TS2304 here where svelte-check 4.7.8 reads it as
/// `number`.
#[test]
fn typecheck_declares_no_global_for_a_rejected_component_s_script() {
    let tsconfig = (
        "tsconfig.json",
        r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"allowJs":true},"include":["src"]}"#,
    );
    let report = check(&[
        tsconfig,
        (
            "src/R.svelte",
            "<script lang=\"ts\">\n\tlet tsx = 1;\n</script>\n\n<div {\n",
        ),
        (
            "src/T.svelte",
            "<script lang=\"ts\">\n\tconst t = await fetch(\"x\");\n</script>\n\n<div {\n",
        ),
        (
            "src/J.svelte",
            "<script>\n\tconst j = await fetch(\"x\");\n</script>\n\n<div {\n",
        ),
        (
            "src/P.svelte",
            "<script lang=\"ts\">\n\timport * as r from \"./R.svelte\";\n\timport * as t from \
             \"./T.svelte\";\n\timport * as j from \"./J.svelte\";\n\tconst s: string = \
             tsx;\n</script>\n\n{r}{s}{t}{j}\n",
        ),
    ]);
    for (line, name) in [(2, "R"), (3, "T"), (4, "J")] {
        let at = format!("src/P.svelte({line},21): error TS2306: File '").native();
        let not_a_module = (report.lines())
            .find(|found| found.starts_with(&at))
            .unwrap_or_else(|| panic!("{report}"));
        let end = format!("src/{name}.svelte' is not a module.");
        assert!(not_a_module.ends_with(&end), "{report}");
    }
    let unbound = "src/P.svelte(5,20): error TS2304: Cannot find name 'tsx'.\n";
    assert!(report.contains(&unbound.native()), "{report}");
}

/// Where every component is one svelte2tsx rejects, a script still reads each as its script, in
/// TypeScript and in JavaScript. svelte-check 4.7.8 reports these lines, its parse error twice.
#[test]
fn typecheck_reads_a_rejected_component_where_no_component_is_checked() {
    let tsconfig = (
        "tsconfig.json",
        r#"{"compilerOptions":{"strict":true,"module":"esnext","moduleResolution":"bundler",
"target":"esnext","types":[],"skipLibCheck":true,"allowJs":true},"include":["src"]}"#,
    );
    let importer = (
        "src/R.ts",
        "import * as x from \"./X.svelte\";\nexport const z: string = x.y;\n",
    );
    for lang in [" lang=\"ts\"", ""] {
        let component = format!("<script{lang}>\n\texport const y = 1;\n</script>\n\n<div {{\n");
        let report = check(&[tsconfig, ("src/X.svelte", &component), importer]);
        assert_eq!(
            report,
            "src/X.svelte(5,6): error attribute_empty_shorthand: Attribute shorthand cannot be \
             empty\nhttps://svelte.dev/e/attribute_empty_shorthand\n\
             src/X.svelte(5,6): error check_rejected: Attribute shorthand cannot be empty\n\
             https://svelte.dev/e/attribute_empty_shorthand\n\
             src/R.ts(2,14): error TS2322: Type 'number' is not assignable to type 'string'.\n\
             \nFound 3 errors in 2 files.\n"
                .native(),
            "{component:?}"
        );
    }
}

/// A named import of a JavaScript component that does not parse is of an untyped module, so it
/// reports only TS7016, though the stand-in has a default export only. A name a typed module does
/// not export is still reported. svelte-check 4.7.8 reports these TypeScript lines.
#[test]
fn typecheck_reports_no_missing_export_of_a_rejected_component() {
    let report = check(&[
        (
            "src/A.svelte",
            "<script lang=\"ts\">\n\timport { foo } from \"./Broken.svelte\";\n\
             \timport { foo as f, bar } from \"./Broken.svelte\";\n\
             \timport { nope } from \"./typed\";\n\tfoo;f;bar;nope;\n</script>\n",
        ),
        (
            "src/Broken.svelte",
            "<script module>\n\texport const fo;\n</script>\n",
        ),
        ("src/typed.ts", "export const x = 1;\n"),
    ]);
    let report = report.replace('\\', "/");
    let path = |file: &str| report.lines().filter(|line| line.starts_with(file)).count();
    let untyped = "error TS7016: Could not find a declaration file for module './Broken.svelte'.";
    let lines: Vec<&str> = report
        .lines()
        .filter(|l| l.starts_with("src/A.svelte"))
        .collect();
    assert_eq!(lines.len(), 3, "{report}");
    assert!(
        lines[0].starts_with(&format!("src/A.svelte(2,22): {untyped}")),
        "{report}"
    );
    assert!(
        lines[1].starts_with(&format!("src/A.svelte(3,32): {untyped}")),
        "{report}"
    );
    assert_eq!(
        lines[2],
        "src/A.svelte(4,11): error TS2305: Module '\"./typed\"' has no exported member 'nope'.",
    );
    assert_eq!(path("src/Broken.svelte"), 2, "{report}");
}

/// An import of a JavaScript component svelte2tsx rejects is of an untyped module, whether or not
/// its script exports: TS7016 alone. A TypeScript one is a module only when its script exports:
/// TS2306 without, and TS1192 for its missing default with. svelte-check 4.7.8 reports these
/// TypeScript lines, beside the parse error of each component.
#[test]
fn typecheck_reads_an_import_of_a_rejected_javascript_component_as_untyped() {
    let component =
        |lang: &str, script: &str| format!("<script{lang}>\n\t{script}\n</script>\n\n<div {{\n");
    let typescript = component(" lang=\"ts\"", "let { v }: { v: number } = $props();");
    let javascript = component("", "let v = 1;");
    let exporting = component("", "export const y = 1;");
    let typescript_exporting = component(" lang=\"ts\"", "export const y = 1;");
    let report = check(&[
        ("src/Ts.svelte", &typescript),
        ("src/Js.svelte", &javascript),
        ("src/JsExport.svelte", &exporting),
        ("src/TsExport.svelte", &typescript_exporting),
        (
            "src/Page.svelte",
            "<script lang=\"ts\">\n\timport Ts from \"./Ts.svelte\";\n\
             \timport Js from \"./Js.svelte\";\n\
             \timport JsExport from \"./JsExport.svelte\";\n\
             \timport TsExport from \"./TsExport.svelte\";\n</script>\n\n\
             <Ts /><Js /><JsExport /><TsExport />\n",
        ),
    ]);
    // Each line's place and code, such as `src/Page.svelte(2,17): error TS2306`.
    let page: Vec<String> = (report.lines())
        .map(|line| line.replace('\\', "/"))
        .filter(|line| line.starts_with("src/Page.svelte"))
        .filter_map(|line| Some(line[..line.find(": error ")? + ": error TS0000".len()].to_owned()))
        .collect();
    assert_eq!(
        page,
        [
            "src/Page.svelte(2,17): error TS2306",
            "src/Page.svelte(3,17): error TS7016",
            "src/Page.svelte(4,23): error TS7016",
            "src/Page.svelte(5,9): error TS1192",
        ],
        "{report}"
    );
}
