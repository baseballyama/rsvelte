//! `rsvelte typecheck` of a project that imports a package linked into `node_modules`, whose
//! files are outside the project: TypeScript reads them as a library's, not as the project's.

use rsvelte_test_harness::NodePackages;

use crate::typecheck::{Native, Project, link, text, typecheck_config, typescript};

/// `app`, whose tsconfig has `compilerOptions` `options` and selects `src`, beside `dep`, which
/// `app/node_modules/dep` links to, with `files` added to both.
pub(crate) fn linked(options: &str, files: &[(&str, &str)]) -> Project {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let tsconfig = format!(
        r#"{{"compilerOptions":{{"strict":true,"noEmit":true,"target":"es2022","module":"esnext",
"moduleResolution":"bundler"{options}}},"include":["src"]}}"#
    );
    let mut all = vec![
        ("app/rsvelte.config.json", config.as_str()),
        ("app/tsconfig.json", tsconfig.as_str()),
    ];
    all.extend_from_slice(files);
    let project = Project::new(&all);
    let modules = project.0.join("app/node_modules");
    std::fs::create_dir_all(&modules).expect("node_modules");
    link("../../dep", modules.join("dep"));
    let svelte = NodePackages::locate().package("svelte");
    link(svelte, modules.join("svelte"));
    project
}

/// `outDir` makes TypeScript check each file of the project against `rootDir`, by default the
/// tsconfig's directory, but not a file an import of a package reaches. `tsc` 7.1 and 6.0 find
/// no error; an import of the same file by its path reports TS6059, and these lines are
/// `tsc` 7.1's.
#[test]
fn typecheck_does_not_check_a_linked_package_file_against_the_root_directory() {
    let typecheck = |import: &str| {
        let main =
            format!("import {{ one }} from '{import}';\nexport const two: number = one + 1;\n");
        let project = linked(
            r#","outDir":"dist","allowImportingTsExtensions":true"#,
            &[
                ("app/src/main.ts", &main),
                (
                    "dep/package.json",
                    r#"{"name":"dep","type":"module","exports":{".":"./src/index.ts"}}"#,
                ),
                ("dep/src/index.ts", "export const one = 1;\n"),
            ],
        );
        let output = project.rsvelte_in("app", &["typecheck"]);
        let report = format!("{}{}", text(&output.stdout), text(&output.stderr));
        (output.status.code(), report, project)
    };
    let (code, report, _project) = typecheck("dep");
    assert_eq!((code, report), (Some(0), String::new()));
    let (code, report, project) = typecheck("../../dep/src/index.ts");
    let file = project.0.join("dep/src/index.ts");
    let app = project.0.join("app");
    assert_eq!(
        (code, report),
        (
            Some(1),
            format!(
                "src/main.ts(1,21): error TS6059: File '{}' is not under 'rootDir' '{}'. \
                 'rootDir' is expected to contain all source files.\n\
                 \nFound 1 error in 1 file.\n",
                typescript(&file),
                typescript(&app)
            )
            .native()
        )
    );
}

/// A component of a linked package is checked where its real path is, which is outside
/// `node_modules`, as svelte-check 4.7.7 and later report it; svelte-check 4.7.6 skipped it,
/// since it did not follow the link. `outDir` adds no TS6059 for it. The expected lines are
/// svelte-check 4.7.8's, with and without `outDir`.
#[test]
fn typecheck_reports_a_linked_package_component_as_svelte_check_does() {
    let wrapper = "<script lang=\"ts\">\n  import Icon from './Icon.svelte';\n  \
                   let { n }: { n: number } = $props();\n  const bad: string = 1;\n\
                   </script>\n\n<Icon />{n}\n";
    for options in [
        r#","types":["svelte"]"#,
        r#","types":["svelte"],"outDir":"dist""#,
    ] {
        let project = linked(
            options,
            &[
                (
                    "app/src/App.svelte",
                    "<script lang=\"ts\">\n  import Wrapper from 'dep/Wrapper.svelte';\n\
                     </script>\n\n<Wrapper />\n",
                ),
                (
                    "dep/package.json",
                    r#"{"name":"dep","type":"module","exports":{"./Wrapper.svelte":
{"svelte":"./src/Wrapper.svelte","default":"./src/Wrapper.svelte"}},
"peerDependencies":{"svelte":"^5"}}"#,
                ),
                ("dep/src/Wrapper.svelte", wrapper),
                (
                    "dep/src/Icon.svelte",
                    "<svg width=\"16\" height=\"16\"></svg>\n",
                ),
            ],
        );
        let output = project.rsvelte_in("app", &["typecheck"]);
        assert_eq!(
            format!("{}{}", text(&output.stdout), text(&output.stderr)),
            format!(
                "../dep/src/Wrapper.svelte(2,20): error TS7016: Could not find a declaration \
                 file for module './Icon.svelte'. '{}' implicitly has an 'any' type.\n\
                 ../dep/src/Wrapper.svelte(4,9): error TS2322: Type 'number' is not assignable \
                 to type 'string'.\n\
                 src/App.svelte(5,2): error TS2741: Property 'n' is missing in type '{{}}' but \
                 required in type '$$ComponentProps'.\n\
                 \nFound 3 errors in 2 files.\n",
                typescript(&project.0.join("dep/src/Icon.svelte"))
            )
            .native(),
            "{options}"
        );
    }
}

/// With `allowJs`, TypeScript loads a JavaScript component that a file of its package imports
/// without a search of `node_modules`. svelte-check 4.8.2 gives the same types.
#[test]
fn typecheck_loads_a_component_its_linked_package_imports_by_another_name() {
    let paths = r#","allowJs":true,"paths":{"~dep/*":["../dep/*"]}"#;
    let allowed = r#","allowJs":true"#;
    let imports = r##""imports":{"#c":"./C.svelte"}"##;
    let exports = r#""exports":{".":"./index.ts","./C.svelte":"./C.svelte"}"#;
    let alias = r#""exports":{".":"./index.ts","./c":"./C.svelte","./C.svelte":"./C.svelte"}"#;
    // A pattern without a file leaves the search, which finds the package's link.
    let fallback = r#","allowJs":true,"paths":{"*":["./types/*"]}"#;
    let exports_none = r#""version":"1.0.0""#;
    for (options, manifest, specifier, loaded) in [
        (allowed, imports, "#c", true),
        (paths, imports, "~dep/C.svelte", true),
        (allowed, exports, "dep/C.svelte", true),
        (allowed, alias, "dep/c", true),
        ("", imports, "#c", false),
        (fallback, exports_none, "dep/C.svelte", false),
    ] {
        let manifest = format!(r#"{{"name":"dep","type":"module","types":"index.ts",{manifest}}}"#);
        let index = format!("/* é😀 */ export {{ default as C }} from '{specifier}';\n");
        let files = [
            ("dep/package.json", manifest.as_str()),
            ("dep/index.ts", index.as_str()),
            (
                "dep/C.svelte",
                "<script>\n\tlet { n } = $props();\n</script>\n\n{n}\n",
            ),
            (
                "app/src/use.ts",
                "import { C } from 'dep';\nexport const c: string = C;\n",
            ),
        ];
        let project = linked(options, &files);
        std::fs::create_dir_all(project.0.join("dep/node_modules")).expect("node_modules");
        link("../../dep", project.0.join("dep/node_modules/dep"));
        let report = text(&project.rsvelte_in("app", &["typecheck"]).stdout);
        assert_eq!(
            report.contains("use.ts(2,14): error TS2322"),
            loaded,
            "{specifier}\n{report}"
        );
        assert_eq!(
            report.contains("error TS7016"),
            !loaded,
            "{specifier}\n{report}"
        );
    }
}

/// The `imports` of `package.json` can name a component of another package. svelte-check 4.8.2
/// gives the same types, and finds the error in the linked package's component, which nothing
/// else imports. The declaration of a stylesheet still needs its option.
#[test]
fn typecheck_reads_a_component_of_another_package_that_imports_name() {
    let component = "<script lang=\"ts\">\n\
                     \tlet { n }: { n: number } = $props();\n\
                     \tn satisfies string;\n\
                     </script>\n\n{n}\n";
    for (imports, specifier) in [
        (r##""#c":"dep/C.svelte""##, "#c"),
        (r##""#dep/*":"dep/*""##, "#dep/C.svelte"),
        (
            r##""#c":{"node":"./none.svelte","default":"dep/C.svelte"}"##,
            "#c",
        ),
    ] {
        let manifest = format!(r#"{{"name":"app","type":"module","imports":{{{imports}}}}}"#);
        let main = format!("import C from '{specifier}';\nexport const c: string = C;\n");
        let files = [
            ("app/package.json", manifest.as_str()),
            ("app/src/use.ts", main.as_str()),
            ("app/src/s.d.css.ts", "export const red: string;\n"),
            ("app/src/style.ts", "export { red } from './s.css';\n"),
            ("dep/package.json", r#"{"name":"dep","type":"module"}"#),
            ("dep/C.svelte", component),
        ];
        let project = linked("", &files);
        let report = text(&project.rsvelte_in("app", &["typecheck"]).stdout);
        for error in [
            "use.ts(2,14): error TS2322",
            "C.svelte(3,4): error TS1360",
            "style.ts(1,21): error TS6263",
        ] {
            assert!(report.contains(error), "{imports}\n{report}");
        }
        assert!(report.contains("Found 3 errors"), "{imports}\n{report}");
    }
}

/// `imports` of two packages under one tsconfig can give a specifier different files.
#[test]
fn typecheck_keeps_what_a_specifier_means_in_each_package() {
    let project = linked(
        "",
        &[
            (
                "app/package.json",
                r##"{"name":"app","type":"module","imports":{"#c":"dep/C.svelte"}}"##,
            ),
            ("app/src/a.ts", "export { default } from '#c';\n"),
            (
                "app/src/b/package.json",
                r##"{"name":"b","type":"module","imports":{"#c":"./c.ts"}}"##,
            ),
            ("app/src/b/c.ts", "export const one = 1;\n"),
            (
                "app/src/b/use.ts",
                "import { one } from '#c';\nexport const two: number = one;\n",
            ),
            ("dep/package.json", r#"{"name":"dep","type":"module"}"#),
            ("dep/C.svelte", "<p>text</p>\n"),
        ],
    );
    let report = text(&project.rsvelte_in("app", &["typecheck"]).stdout);
    assert!(!report.contains("use.ts"), "{report}");
}

/// The markup's `import()` loads `lib/f.ts` only until `#d` has the meaning `lib` gives it. The
/// type of another package's module reads as before.
#[test]
fn typecheck_ends_where_an_import_changes_the_files_it_reaches() {
    let project = linked(
        "",
        &[
            (
                "app/package.json",
                r##"{"name":"app","type":"module","imports":{"#d":"./lib/f.ts","#t":"dep/t.ts"}}"##,
            ),
            (
                "app/lib/package.json",
                r##"{"name":"lib","type":"module","imports":{"#d":"dep/C.svelte"}}"##,
            ),
            ("app/lib/f.ts", "export { default } from '#d';\n"),
            (
                "app/src/App.svelte",
                "{#await import('#d')}<p>text</p>{/await}\n",
            ),
            (
                "app/src/use.ts",
                "import type { T } from '#t';\nexport const t: T = { a: 'x' };\n",
            ),
            ("dep/package.json", r#"{"name":"dep","type":"module"}"#),
            ("dep/C.svelte", "<p>text</p>\n"),
            ("dep/t.ts", "export interface T { a: number }\n"),
        ],
    );
    let report = text(&project.rsvelte_in("app", &["typecheck"]).stdout);
    assert!(report.contains("use.ts(2,23): error TS2322"), "{report}");
}
