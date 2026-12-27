//! `rsvelte typecheck` over a component with its declaration beside it, as `svelte-package` writes
//! them: an import reads the declaration. The expected lines are svelte-check 4.8.2's.

use crate::typecheck::{Native, Project, link, text, typecheck_config, typescript};

const DECLARATION: &str = "import { SvelteComponent } from \"svelte\";\n\
                           export default class C extends SvelteComponent<{ icon: number }> {}\n";
/// Its props read as `any`.
const JAVASCRIPT: &str = "<script>\n\texport let icon;\n</script>\n\n{icon}\n";
/// Its props disagree with the declaration, and it has an error of its own.
const TYPESCRIPT: &str = "<script lang=\"ts\">\n\tlet { icon }: { icon: string } = $props();\n\
                          \tconst own: number = \"s\";\n</script>\n\n{icon}{own}\n";
const BARREL: &str = "export { default as C } from \"./C.svelte\";\n";
const EXPORTS: &str = r#"{"name":"dep","type":"module","exports":{".":{"types":"./index.d.ts"}}}"#;
const NO_EXPORTS: &str = r#"{"name":"dep","type":"module"}"#;

const BUNDLER: &str = r#""module":"esnext","moduleResolution":"bundler""#;

/// The declaration's props, as `src/Page.svelte` breaks them.
const DECLARED: &str = "src/Page.svelte(5,13): error TS2353: Object literal may only specify \
                        known properties, and '\"bogus\"' does not exist in type \
                        'Properties<{ icon: number; }, any>'.\n\
                        src/Page.svelte(6,4): error TS2322: Type 'string' is not assignable to \
                        type 'number'.\n\
                        src/Page.svelte(7,2): error TS2322: Type '{}' is not assignable to type \
                        'Properties<{ icon: number; }, any> | undefined'.\n";

/// A project whose page imports `C` with `import`, under the options `module`, with `files`
/// beside.
fn project(import: &str, module: &str, files: &[(&str, &str)]) -> Project {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let tsconfig = format!(
        r#"{{"compilerOptions":{{"strict":true,{module},"target":"esnext","types":[],
"skipLibCheck":true,"noEmit":true}},"include":["src"]}}"#
    );
    let page = format!(
        "<script lang=\"ts\">\nimport {import};\n</script>\n\n\
         <C icon={{1}} bogus={{1}} />\n<C icon=\"str\" />\n<C />\n"
    );
    let mut all = vec![
        ("package.json", r#"{"type":"module"}"#),
        ("rsvelte.config.json", config.as_str()),
        ("tsconfig.json", &tsconfig),
        ("src/Page.svelte", &page),
    ];
    all.extend_from_slice(files);
    Project::new(&all)
}

fn report(project: &Project) -> String {
    let output = project.rsvelte(&["typecheck"]);
    format!("{}{}", text(&output.stdout), text(&output.stderr))
}

/// A package's component that its `index.d.ts` exports again, or that an import names by its
/// path, is typed by its declaration, whatever language its source has and however modules
/// resolve.
#[test]
fn typecheck_reads_a_package_component_by_the_declaration_beside_it() {
    let node = r#""module":"node16","moduleResolution":"node16""#;
    let allowed = format!(r#"{BUNDLER},"allowJs":true"#);
    let declaration = "node_modules/dep/C.svelte.d.ts";
    let barrel = "{ C } from \"dep\"";
    let cells = [
        (barrel, BUNDLER, EXPORTS, JAVASCRIPT, declaration),
        (barrel, BUNDLER, EXPORTS, TYPESCRIPT, declaration),
        (barrel, &allowed, EXPORTS, JAVASCRIPT, declaration),
        (barrel, node, EXPORTS, JAVASCRIPT, declaration),
        (
            barrel,
            BUNDLER,
            EXPORTS,
            JAVASCRIPT,
            "node_modules/dep/C.d.svelte.ts",
        ),
        (
            "C from \"dep/C.svelte\"",
            BUNDLER,
            NO_EXPORTS,
            JAVASCRIPT,
            declaration,
        ),
    ];
    for (import, module, package, component, declaration) in cells {
        let project = project(
            import,
            module,
            &[
                ("node_modules/dep/package.json", package),
                ("node_modules/dep/index.d.ts", BARREL),
                ("node_modules/dep/C.svelte", component),
                (declaration, DECLARATION),
            ],
        );
        assert_eq!(
            report(&project),
            format!("{DECLARED}\nFound 3 errors in 1 file.\n").native(),
            "{import} {module} {component} {declaration}"
        );
    }
}

/// A linked package is outside `node_modules`, where a component is a file of the project; one
/// that only imports reach is not loaded where they read its declaration, so it is not checked.
#[test]
fn typecheck_does_not_check_a_linked_component_its_imports_read_by_declaration() {
    let project = project(
        "{ C } from \"dep\"",
        BUNDLER,
        &[
            ("packages/dep/package.json", EXPORTS),
            ("packages/dep/index.d.ts", BARREL),
            ("packages/dep/C.svelte", TYPESCRIPT),
            ("packages/dep/C.svelte.d.ts", DECLARATION),
        ],
    );
    std::fs::create_dir_all(project.0.join("node_modules")).expect("node_modules");
    link("../packages/dep", project.0.join("node_modules/dep"));
    assert_eq!(
        report(&project),
        format!("{DECLARED}\nFound 3 errors in 1 file.\n").native()
    );
}

/// The project's own component is checked too, since the tsconfig selects it.
#[test]
fn typecheck_checks_a_project_component_whose_imports_read_its_declaration() {
    let project = project(
        "C from \"./C.svelte\"",
        BUNDLER,
        &[
            ("src/C.svelte", TYPESCRIPT),
            ("src/C.svelte.d.ts", DECLARATION),
        ],
    );
    let own = "src/C.svelte(3,8): error TS2322: Type 'string' is not assignable to type \
               'number'.\n";
    assert_eq!(
        report(&project),
        format!("{own}{DECLARED}\nFound 4 errors in 2 files.\n").native()
    );
}

/// What only that component's source imports is loaded: a component of the project is checked, and
/// one of a package without a declaration is untyped.
#[test]
fn typecheck_reads_what_a_component_with_a_declaration_imports() {
    let source = "<script lang=\"ts\">\n\timport D from \"../lib/D.svelte\";\n\
                  \timport Plain from \"dep/Plain.svelte\";\n</script>\n\n<D /><Plain />\n";
    let project = project(
        "C from \"./C.svelte\"",
        BUNDLER,
        &[
            ("src/C.svelte", source),
            ("src/C.svelte.d.ts", DECLARATION),
            (
                "lib/D.svelte",
                "<script lang=\"ts\">\n\tconst own: number = \"s\";\n</script>\n\n{own}\n",
            ),
            ("node_modules/dep/package.json", NO_EXPORTS),
            ("node_modules/dep/Plain.svelte", JAVASCRIPT),
        ],
    );
    let plain = typescript(&project.0.join("node_modules/dep/Plain.svelte"));
    let report = report(&project);
    for line in [
        "lib/D.svelte(2,8): error TS2322: Type 'string' is not assignable to type 'number'.\n"
            .to_owned(),
        format!(
            "src/C.svelte(3,20): error TS7016: Could not find a declaration file for module \
             'dep/Plain.svelte'. '{plain}' implicitly has an 'any' type.\n"
        ),
        "\nFound 5 errors in 3 files.\n".to_owned(),
    ] {
        assert!(report.contains(&line.native()), "{line}{report}");
    }
}

/// Under `node16`, a script that is alone with a linked package still reads the declaration, and
/// a message names the component by its own path.
#[test]
fn typecheck_reads_the_declaration_in_a_project_without_components() {
    let config = typecheck_config(&rsvelte_test_harness::shipped_content_mapper());
    let project = Project::new(&[
        ("package.json", r#"{"type":"module"}"#),
        ("rsvelte.config.json", &config),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"strict":true,"module":"node16","target":"esnext","types":[],
"skipLibCheck":true,"noEmit":true},"include":["src"]}"#,
        ),
        (
            "src/use.ts",
            "import { C } from \"dep\";\nexport const c: string = C;\n",
        ),
        ("packages/dep/package.json", EXPORTS),
        ("packages/dep/index.d.ts", BARREL),
        ("packages/dep/C.svelte", TYPESCRIPT),
        ("packages/dep/C.svelte.d.ts", DECLARATION),
    ]);
    std::fs::create_dir_all(project.0.join("node_modules")).expect("node_modules");
    link("../packages/dep", project.0.join("node_modules/dep"));
    assert_eq!(
        report(&project),
        "src/use.ts(2,14): error TS2322: Type 'typeof C' is not assignable to type 'string'.\n\n\
         Found 1 error in 1 file.\n"
            .native()
    );
}

/// A message that names a type of such a component names its file as it is on the disk.
#[test]
fn typecheck_names_a_component_with_a_declaration_by_its_own_path() {
    let source = "<script module lang=\"ts\">\n\texport interface Props { icon: string }\n\
                  </script>\n\n<script lang=\"ts\">\n\
                  \timport type { Props as Declared } from \"./C.svelte\";\n\
                  \tconst own: Props = {} as Declared;\n</script>\n\n{own.icon}\n";
    let declaration = format!("export interface Props {{ icon: number }}\n{DECLARATION}");
    let project = project(
        "C from \"./C.svelte\"",
        BUNDLER,
        &[
            ("src/C.svelte", source),
            ("src/C.svelte.d.ts", &declaration),
        ],
    );
    let report = report(&project);
    assert!(
        report.contains("src/C.svelte\").Props' is not assignable")
            && !report.contains(".rsvelte."),
        "{report}"
    );
}
