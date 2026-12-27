use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::pipeline::{RunOptions, Sharing, run};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::TaskOutput;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_check::{TypeScriptDocument, TypeScriptView};
use rsvelte_typescript_semantic::Resolved;
use rsvelte_typescript_tree::Parsed;

fn registry() -> Registry {
    let mut registry = Registry::new();
    rsvelte_typescript_compile::register(&mut registry);
    rsvelte_typescript_format::register(&mut registry);
    rsvelte_typescript_lint::register(&mut registry);
    rsvelte_typescript_check::register(&mut registry);
    rsvelte_typescript_semantic::register(&mut registry);
    registry
}

fn task(source: &str, identifier: &str) -> TaskOutput {
    task_at("input.ts", source, identifier)
}

fn task_at(path: &str, source: &str, identifier: &str) -> TaskOutput {
    let registry = registry();
    let document = Document::new(path, source).expect("valid text");
    let mut results = run(
        &registry,
        &[document],
        &RunOptions {
            tasks: &[identifier],
            sharing: Sharing::Shared,
            threads: Some(1),
        },
    )
    .expect("registered task");
    let mut result = results.pop().expect("one document");
    assert!(result.panic.is_none(), "{:?}", result.panic);
    result.outputs.pop().expect("one output").1
}

#[test]
fn javascript_and_typescript_extensions_select_shared_tasks() {
    let registry = registry();
    for (path, selected) in [
        ("input.ts", true),
        ("input.mts", true),
        ("input.cts", true),
        ("types.d.ts", true),
        ("input.js", true),
        ("input.mjs", true),
        ("input.cjs", true),
        ("input.jsx", false),
        ("input.tsx", false),
        ("input.svelte", false),
        ("README", false),
    ] {
        let document = Document::new(path, "").expect("valid text");
        assert_eq!(
            rsvelte_typescript_tree::matches(&document),
            selected,
            "{path}"
        );
        assert_eq!(
            registry.artifacts().provides::<TypeScriptView>(&document),
            selected,
            "{path}"
        );
        let result = run(
            &registry,
            &[document],
            &RunOptions {
                tasks: &[],
                sharing: Sharing::Shared,
                threads: Some(1),
            },
        )
        .expect("known tasks");
        assert_eq!(
            result[0].outputs.len(),
            if selected { 3 } else { 0 },
            "{path}"
        );
    }
}

#[test]
fn compilation_erases_types_and_keeps_runtime_statements() {
    let output = task(
        concat!(
            "import type { Props } from './props';\n",
            "interface Result { value: string }\n",
            // Quoted as the printer quotes, so only the types differ.
            "export const value: string = \"hello\";"
        ),
        "ts.compile/default",
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(output.files[0].text, "export const value = \"hello\";\n");
}

#[test]
fn compilation_lowers_enums_and_namespaces() {
    for (source, compiled) in [
        (
            "export enum Color { Red }",
            "export var Color;\n(function(Color) {\n\tColor[Color[\"Red\"] = 0] = \
                \"Red\";\n})(Color || (Color = {}));\n",
        ),
        (
            "export namespace Color { export const red = 1; }",
            "export var Color;\n(function(Color) {\n\tColor.red = 1;\n})(Color || (Color = {}));\n",
        ),
    ] {
        let output = task(source, "ts.compile/default");
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        assert_eq!(output.files[0].text, compiled, "{source}");
    }
}

#[test]
fn compilation_stops_only_where_typescripts_parser_does() {
    // TypeScript 6.0.3's transpileModule emits each; only its checker reports their errors.
    for (source, compiled) in [
        ("export class any {}", "export class any {}\n"),
        (
            "interface string {}\nexport type object = 1;",
            "export {};\n",
        ),
        (
            "export class C { static public x = 1; }",
            "export class C {\n\tstatic x = 1;\n}\n",
        ),
        (
            "export class C { declare accessor x = 1; }",
            "export class C {}\n",
        ),
        (
            "export class C { accessor a = 1; }",
            "export class C {\n\taccessor a = 1;\n}\n",
        ),
    ] {
        let output = task(source, "ts.compile/default");
        assert!(
            output.diagnostics.is_empty(),
            "{source}: {:?}",
            output.diagnostics
        );
        assert_eq!(output.files[0].text, compiled, "{source}");
    }
    let output = task("export class C { m( }", "ts.compile/default");
    assert_eq!(output.diagnostics[0].code, "parse_error");
}

#[test]
fn compilation_emits_past_the_checker_errors_oxc_gives_tsc_codes() {
    // TypeScript 6.0.3's transpileModule emits each and reports nothing.
    for (source, compiled) in [
        ("readonly let x = 1;", "\"use strict\";\nlet x = 1;\n"),
        (
            "function f(...a,) {}",
            "\"use strict\";\nfunction f(...a) {}\n",
        ),
        ("let f = ()\n=> 1;", "\"use strict\";\nlet f = () => 1;\n"),
        ("a?.`c`;", "\"use strict\";\na `c`;\n"),
        (
            "class C { set a(...b) {} }",
            "\"use strict\";\nclass C {\n\tset a(...b) {}\n}\n",
        ),
        // tsc drops a constructor's decorators and a statement's, and keeps a parameter's.
        (
            "class C { @d constructor() {} }",
            "\"use strict\";\nclass C {\n\tconstructor() {}\n}\n",
        ),
        ("@d export default 1;", "export default 1;\n"),
        (
            "function f(@d x) {}",
            "\"use strict\";\nfunction f(@d x) {}\n",
        ),
        (
            "const o = { m(@d x) {} };",
            "\"use strict\";\nconst o = { m(@d x) {} };\n",
        ),
    ] {
        let output = task(source, "ts.compile/default");
        assert!(
            output.diagnostics.is_empty(),
            "{source}: {:?}",
            output.diagnostics
        );
        assert_eq!(output.files[0].text, compiled, "{source}");
    }
    // tsc prints in parentheses a tag's optional chain it erased any type from, and only that.
    for (source, compiled) in [
        ("a?.b!`c`;", "(a?.b) `c`;"),
        ("a?.b<T>`c`;", "(a?.b) `c`;"),
        ("a?.b!!`c`;", "(a?.b) `c`;"),
        ("a?.[0]!`c`;", "(a?.[0]) `c`;"),
        ("a?.b()!`c`;", "(a?.b()) `c`;"),
        ("a?.b!.c`d`;", "(a?.b.c) `d`;"),
        ("a?.b!\n`c`;", "(a?.b) `c`;"),
        ("a?.b<T>()`c`;", "(a?.b()) `c`;"),
        ("a?.b<T>(1)`c`;", "(a?.b(1)) `c`;"),
        ("a?.b.c<T>()`d`;", "(a?.b.c()) `d`;"),
        ("a?.[0]<T>()`c`;", "(a?.[0]()) `c`;"),
        ("a?.<T>()`c`;", "(a?.()) `c`;"),
        ("a?.b?.<T>()`c`;", "(a?.b?.()) `c`;"),
        ("a?.b<T>().c`d`;", "(a?.b().c) `d`;"),
        ("a?.b(x as any)`c`;", "(a?.b(x)) `c`;"),
        ("a?.b`${x as any}`;", "(a?.b) `${x}`;"),
        ("a?.b`${x!}`;", "(a?.b) `${x}`;"),
        ("a?.b`${(y: T) => y}`;", "(a?.b) `${(y) => y}`;"),
        ("a?.b(x)`${x as any}`;", "(a?.b(x)) `${x}`;"),
        ("a?.b.c`${x as any}`;", "(a?.b.c) `${x}`;"),
        ("a?.b`c`;", "a?.b `c`;"),
        ("a?.b`${x}`;", "a?.b `${x}`;"),
        ("a?.b()`c`;", "a?.b() `c`;"),
        ("a?.b(x)`c`;", "a?.b(x) `c`;"),
    ] {
        let output = task(source, "ts.compile/default");
        assert!(
            output.diagnostics.is_empty(),
            "{source}: {:?}",
            output.diagnostics
        );
        let compiled = format!("\"use strict\";\n{compiled}\n");
        assert_eq!(output.files[0].text, compiled, "{source}");
    }
    // tsc keeps the `static`, which oxc's trees drop.
    for source in [
        "({ static m() {} });",
        "static let x = 1;",
        "class C { static accessor constructor = 1; }",
    ] {
        let output = task(source, "ts.compile/default");
        assert!(output.files.is_empty(), "{source}: {:?}", output.files);
    }
}

#[test]
fn compilation_reads_a_static_method_named_constructor_as_tsc_does() {
    // TypeScript 6.0.3's parser reads each as the constructor, and its emit rewrites the
    // constructor of a class with TypeScript in it without its modifiers.
    for (source, members) in [
        (
            "class C { @d static constructor() {} }",
            "\tconstructor() {}\n",
        ),
        (
            "class C { @d static \"constructor\"() {} }",
            "\tconstructor() {}\n",
        ),
        (
            "class C { private static async constructor() { await 1; } }",
            "\tconstructor() {\n\t\tawait 1;\n\t}\n",
        ),
        (
            "class C { static constructor() {} x: number = 1; }",
            "\tconstructor() {}\n\tx = 1;\n",
        ),
        // TypeScript anywhere in the class counts, down to its method bodies.
        (
            "class C { static constructor() {} m(a?) {} }",
            "\tconstructor() {}\n\tm(a) {}\n",
        ),
        (
            "class C { static constructor() { type T = 1; } }",
            "\tconstructor() {}\n",
        ),
        (
            "class C { static constructor() { enum E { A } } }",
            concat!(
                "\tconstructor() {\n\t\tlet E;\n\t\t(function(E) {\n",
                "\t\t\tE[E[\"A\"] = 0] = \"A\";\n\t\t})(E || (E = {}));\n\t}\n",
            ),
        ),
        (
            "class C { static constructor() { declare let x; } }",
            "\tconstructor() {}\n",
        ),
        (
            "class C { static constructor() { function f(); function f() {} } }",
            "\tconstructor() {\n\t\tfunction f() {}\n\t}\n",
        ),
        // A field with a computed name, or a `static` one with a value, counts in a declaration.
        (
            "class C { static constructor() {} static s = 1; }",
            "\tconstructor() {}\n\tstatic s = 1;\n",
        ),
        (
            "class C { static constructor() {} [\"x\"] = 1; }",
            "\tconstructor() {}\n\t[\"x\"] = 1;\n",
        ),
        (
            "class C { static constructor() {} static s; }",
            "\tstatic constructor() {}\n\tstatic s;\n",
        ),
        // A class without TypeScript, and a generator, it leaves as they are.
        (
            "class C { static constructor() {} }",
            "\tstatic constructor() {}\n",
        ),
        (
            "class C { @d static *constructor() {} }",
            "\t@d static *constructor() {}\n",
        ),
    ] {
        let output = task(source, "ts.compile/default");
        let compiled = format!("\"use strict\";\nclass C {{\n{members}}}\n");
        assert_eq!(output.files[0].text, compiled, "{source}");
    }
    // A class a namespace exports is transformed, and a class expression is not.
    for (source, compiled) in [
        (
            "namespace N { export class C { static constructor() {} } }",
            concat!(
                "\"use strict\";\nvar N;\n(function(N) {\n\tclass C {\n\t\tconstructor() {}\n",
                "\t}\n\tN.C = C;\n})(N || (N = {}));\n",
            ),
        ),
        (
            "let D = class { static constructor() {} static s = 1; };",
            "\"use strict\";\nlet D = class {\n\tstatic constructor() {}\n\tstatic s = 1;\n};\n",
        ),
    ] {
        assert_eq!(
            task(source, "ts.compile/default").files[0].text,
            compiled,
            "{source}"
        );
    }
    // Its parameter property is one too.
    let output = task(
        "class C { static constructor(public x) {} }",
        "ts.compile/default",
    );
    assert_eq!(output.diagnostics[0].code, "compile_unsupported");
}

#[test]
fn compilation_refuses_an_assignment_target_oxc_recovers_without_its_text() {
    // oxc recovers each with a member that has no name, which would print text the file lacks.
    for source in [
        "1 = 2;",
        "f() = 1;",
        "x++ = 1;",
        "for (1 of []) {}",
        "[a + 1] = [1];",
    ] {
        let output = task(source, "ts.compile/default");
        assert!(output.files.is_empty(), "{source}: {:?}", output.files);
        assert_eq!(output.diagnostics[0].code, "parse_error", "{source}");
    }
    // The refusal names the target, not an error before it the emit lets pass.
    let output = task("class any {}\n1 = 2;", "ts.compile/default");
    assert_eq!(output.diagnostics[0].span.start_offset, 13);
}

#[test]
fn compilation_erases_the_types_of_an_accessor() {
    // TypeScript 6.0.3's transpileModule output for each.
    for (source, compiled) in [
        ("private accessor x = 1;", "accessor x = 1;"),
        ("accessor x: number;", "accessor x;"),
        ("accessor x!: number;", "accessor x;"),
        ("override accessor x = 1;", "accessor x = 1;"),
        ("public static accessor x = 1;", "static accessor x = 1;"),
    ] {
        let output = task(
            &format!("export class C {{ {source} }}"),
            "ts.compile/default",
        );
        assert!(
            output.diagnostics.is_empty(),
            "{source}: {:?}",
            output.diagnostics
        );
        let compiled = format!("export class C {{\n\t{compiled}\n}}\n");
        assert_eq!(output.files[0].text, compiled, "{source}");
    }
}

#[test]
fn compilation_refuses_types_that_need_runtime_lowering() {
    let output = task(
        "export class Point { constructor(public x: number) {} }",
        "ts.compile/default",
    );
    assert!(output.files.is_empty());
    assert_eq!(output.diagnostics[0].code, "compile_unsupported");
}

#[test]
fn formatting_preserves_type_annotations() {
    let output = task("export const value:string='hello'", "ts.format/default");
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(
        output.files[0].text,
        "export const value: string = \"hello\";\n"
    );
}

#[test]
fn formatting_keeps_types_and_breaks_at_eighty_columns() {
    let output = task(
        "type Value = 'aaaaaaaaaaaa' | 'bbbbbbbbbbbb' | 'cccccccccccc' | 'dddddddddddd' | \
            'eeeeeeee';",
        "ts.format/default",
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(
        output.files[0].text,
        "type Value =\n  | \"aaaaaaaaaaaa\"\n  | \"bbbbbbbbbbbb\"\n  | \"cccccccccccc\"\n  | \
            \"dddddddddddd\"\n  | \"eeeeeeee\";\n"
    );
}

#[test]
fn lint_reports_unused_bindings_and_keeps_used_exports() {
    let output = task(
        "const unused: string = 'hello'; export const used: number = 1;",
        "ts.lint/default",
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(
        output.files[0]
            .text
            .contains("'unused' is assigned a value but never used."),
        "{}",
        output.files[0].text
    );
    assert!(
        !output.files[0].text.contains("'used' is"),
        "{}",
        output.files[0].text
    );
}

// ESLint sorts by position; a reassignment moves `a`'s finding after `b`'s declaration.
#[test]
fn lint_findings_are_in_source_order_not_declaration_order() {
    let output = task("let a = 1; let b = 2; a = 3;", "ts.lint/default");
    let text = &output.files[0].text;
    let a = text.find("'a' is").expect("a is unused");
    let b = text.find("'b' is").expect("b is unused");
    assert!(b < a, "{text}");
}

#[test]
fn invalid_source_is_reported_by_each_tree_task() {
    for identifier in ["ts.compile/default", "ts.format/default", "ts.lint/default"] {
        let output = task("const = ;", identifier);
        assert!(output.files.is_empty(), "{identifier}");
        assert_eq!(output.diagnostics[0].code, "parse_error");
    }
}

#[test]
fn parse_and_scope_facts_are_cached_in_one_document() {
    let registry = registry();
    let document =
        Document::new("input.ts", "export const value: number = 1;").expect("valid text");
    let context = DocumentContext::new(&document, registry.artifacts());
    assert!(
        std::ptr::eq(context.get::<Parsed>(), context.get::<Parsed>()),
        "parsing must be shared"
    );
    assert!(
        std::ptr::eq(context.get::<Resolved>(), context.get::<Resolved>()),
        "scope facts must be shared"
    );
    assert_eq!(
        context
            .get::<Resolved>()
            .as_ref()
            .expect("valid parse")
            .scoping()
            .symbols_len(),
        1
    );
}

#[test]
fn type_check_view_keeps_all_source_and_maps_utf8_offsets() {
    let registry = registry();
    let source = "export const message: string = '日本語';\n";
    let document = Document::new("input.ts", source).expect("valid text");
    let context = DocumentContext::new(&document, registry.artifacts());
    let view = context
        .facet::<TypeScriptView>()
        .expect("provided")
        .as_ref()
        .expect("valid view");
    let TypeScriptDocument::Checked(checked) = view else {
        panic!("TypeScript is checked")
    };
    let (projection, map_back) = (&*checked.projection, checked.map_back);
    assert_eq!(projection.out, source);
    let start = source.find("日本語").expect("test text") as u32;
    let span = Span::new(start, start + "日本語".len() as u32);
    assert_eq!(map_back(projection, span), Some(span));
    let end = source.len() as u32;
    assert_eq!(
        map_back(projection, Span::new(end, end)),
        Some(Span::new(end, end))
    );
}

#[test]
fn type_check_view_does_not_depend_on_the_parser() {
    let registry = registry();
    let source = "export const value: number = ;\n";
    let document = Document::new("input.ts", source).expect("valid text");
    let context = DocumentContext::new(&document, registry.artifacts());
    let view = context
        .facet::<TypeScriptView>()
        .expect("provided")
        .as_ref()
        .expect("valid view");
    let TypeScriptDocument::Checked(checked) = view else {
        panic!("TypeScript is checked")
    };
    assert_eq!(checked.projection.out, source);
    assert!(
        context.get::<Parsed>().is_err(),
        "positive control: the parser rejects this source"
    );
}

#[test]
fn the_shared_checker_selects_standalone_typescript() {
    let mut registry = registry();
    registry.finish_task(rsvelte_typescript_check::Check {
        identifier: "ts.check/default",
        documents: rsvelte_typescript_check::Documents::WithTypeScriptView,
        tsc: None,
        stand_in: None,
        imported: None,
        languages: false,
    });
    let document = Document::new("input.ts", "const value: number = 1;").expect("valid text");
    let results = run(
        &registry,
        &[document],
        &RunOptions {
            tasks: &["ts.check/default"],
            sharing: Sharing::Shared,
            threads: Some(1),
        },
    )
    .expect("known task");
    assert!(results[0].panic.is_none(), "{:?}", results[0].panic);
    assert_eq!(
        results[0].outputs[0].1.diagnostics[0].code,
        "check_unconfigured"
    );
}

#[test]
fn javascript_uses_its_own_syntax_mode_in_shared_tasks() {
    for path in ["input.js", "input.mjs", "input.cjs"] {
        let compiled = task_at(
            path,
            "export const value = a < b > (c);",
            "ts.compile/default",
        );
        assert!(
            compiled.diagnostics.is_empty(),
            "{path}: {:?}",
            compiled.diagnostics
        );
        assert_eq!(
            compiled.files[0].text, "export const value = a < b > (c);\n",
            "{path}"
        );
        let formatted = task_at(path, "export const value=a<b>(c)", "ts.format/default");
        assert!(
            formatted.diagnostics.is_empty(),
            "{path}: {:?}",
            formatted.diagnostics
        );
        assert_eq!(
            formatted.files[0].text, "export const value = (a < b) > c;\n",
            "{path}"
        );
        assert_eq!(formatted.files[0].name, "js", "{path}");
        let linted = task_at(
            path,
            "const unused = 1; export const used = 2;",
            "ts.lint/default",
        );
        assert!(
            linted.diagnostics.is_empty(),
            "{path}: {:?}",
            linted.diagnostics
        );
        assert!(
            linted.files[0]
                .text
                .contains("'unused' is assigned a value but never used."),
            "{path}"
        );
        assert!(!linted.files[0].text.contains("'used' is"), "{path}");
        for identifier in ["ts.compile/default", "ts.format/default", "ts.lint/default"] {
            let invalid = task_at(path, "const value: number = 1;", identifier);
            assert!(invalid.files.is_empty(), "{path}: {identifier}");
            assert_eq!(
                invalid.diagnostics[0].code, "parse_error",
                "{path}: {identifier}"
            );
        }
    }
    let compiled = task("export const value = a < b > (c);", "ts.compile/default");
    assert_eq!(compiled.files[0].text, "export const value = a(c);\n");
}

/// A JavaScript module is checked as the tsconfig says: `checkJs` or `// @ts-check` decides,
/// as svelte-check leaves it to TypeScript.
#[test]
fn a_javascript_document_is_type_checked() {
    let mut registry = registry();
    registry.finish_task(rsvelte_typescript_check::Check {
        identifier: "ts.check/default",
        documents: rsvelte_typescript_check::Documents::WithTypeScriptView,
        tsc: None,
        stand_in: None,
        imported: None,
        languages: false,
    });
    for path in ["input.js", "input.mjs", "input.cjs"] {
        let document = Document::new(path, "export const value = 1;").expect("valid text");
        let context = DocumentContext::new(&document, registry.artifacts());
        let Some(Ok(TypeScriptDocument::Checked(checked))) = context.facet::<TypeScriptView>()
        else {
            panic!("{path} is checked");
        };
        assert_eq!(checked.projection.out, "export const value = 1;", "{path}");
    }
}
