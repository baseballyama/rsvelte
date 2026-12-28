//! Type erasure and the TypeScript it refuses. Printed and refused forms are the official
//! compiler's (svelte 5.57.3 on the same statements in `<script lang="ts">`).

use oxc_allocator::{Allocator, CloneIn};
use oxc_ast_visit::VisitMut;
use oxc_parser::Parser;
use oxc_span::SourceType;
use rsvelte_typescript_compile::emit;
use rsvelte_typescript_compile::features::{
    Feature, first_erasure_feature, first_runtime_feature, first_svelte_runtime_feature_where,
};
use rsvelte_typescript_compile::print::print;
use rsvelte_typescript_compile::strip::Strip;

fn erase(source_text: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source_text, SourceType::ts()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let output = Allocator::default();
    let mut program = parsed.program.clone_in(&output);
    Strip::new(&output).visit_program(&mut program);
    print(&program)
}

/// Prints JavaScript the way [`erase`] does, so a test states its expectation as source.
fn javascript(source_text: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source_text, SourceType::mjs()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    print(&parsed.program)
}

fn feature(source_text: &str) -> Option<(Feature, String)> {
    found(source_text, first_runtime_feature)
}

fn erasure_feature(source_text: &str) -> Option<(Feature, String)> {
    found(source_text, first_erasure_feature)
}

fn svelte_feature(source_text: &str) -> Option<(Feature, String)> {
    found(source_text, |program| {
        first_svelte_runtime_feature_where(program, |_| true)
    })
}

fn found(
    source_text: &str,
    find: fn(&oxc_ast::ast::Program<'_>) -> Option<(Feature, oxc_span::Span)>,
) -> Option<(Feature, String)> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source_text, SourceType::ts()).parse();
    find(&parsed.program).map(|(feature, span)| {
        (
            feature,
            source_text[span.start as usize..span.end as usize].to_owned(),
        )
    })
}

#[test]
fn types_are_erased() {
    for (typescript, erased) in [
        ("let x = f<string>(\"a\");", "let x = f(\"a\");"),
        ("let x = new Map<string, number>();", "let x = new Map();"),
        ("let x = a < b > (c);", "let x = a(c);"),
        ("let x = a < b && c > (a);", "let x = a < b && c > a;"),
        ("let x: number = (y as any)!;", "let x = y;"),
        ("(x as any).y = 1; x! = 2;", "x.y = 1; x = 2;"),
        ("a?.b!.c;", "a?.b.c;"),
        (
            "function f<T>(this: T, a?: T, ...b: T[]): T {}",
            "function f(a, ...b) {}",
        ),
        ("const g = <T,>(a: T): T => a;", "const g = (a) => a;"),
        ("let y!: number;", "let y;"),
        (
            "class A<T> extends B<T> implements C { declare x: T; y?: T; private z = 1; m(): void \
                {} n(): void; [k: string]: any }",
            "class A extends B { y; z = 1; m() {} }",
        ),
        (
            "abstract class A { abstract m(): void; abstract p: number; }",
            "class A {}",
        ),
        ("try {} catch (e: unknown) {}", "try {} catch (e) {}"),
    ] {
        assert_eq!(erase(typescript), javascript(erased), "{typescript}");
    }
}

#[test]
fn type_only_statements_are_removed() {
    let typescript = "\
        import type A from 'a';\n\
        import { type B } from 'b';\n\
        import { type C, D } from 'c';\n\
        import {} from 'e';\n\
        export type { F } from 'f';\n\
        export { type G };\n\
        export interface H {}\n\
        export type I = string;\n\
        interface J { j: number }\n\
        type K = string;\n\
        declare const l: number;\n\
        declare function m(): void;\n\
        function n(): void;\n\
        function n() {}\n\
        namespace O { export type P = string; }\n\
        declare module 'q' {}\n\
        export default interface R {}\n\
        let s = 1;";
    assert_eq!(
        erase(typescript),
        javascript("import { D } from 'c'; import {} from 'e'; function n() {} let s = 1;")
    );
}

#[test]
fn constructs_with_a_runtime_value_are_found() {
    assert_eq!(
        feature("enum Color { Red }\nlet x = 1;"),
        Some((Feature::Enum, "enum Color { Red }".to_owned()))
    );
    assert_eq!(
        feature("export enum E { A }"),
        Some((Feature::Enum, "enum E { A }".to_owned()))
    );
    assert_eq!(
        feature("namespace N { export type A = string; export interface B { b: number } }"),
        None
    );
    assert_eq!(
        feature("namespace N { export const a = 1; }"),
        Some((
            Feature::NamespaceWithValues,
            "namespace N { export const a = 1; }".to_owned()
        ))
    );
    // Upstream visits the body first, so an enum inside wins over the namespace.
    assert_eq!(
        feature("namespace N { const q = 1; enum E { A } }"),
        Some((Feature::Enum, "enum E { A }".to_owned()))
    );
    assert_eq!(
        feature("class A { constructor(private a) {} }"),
        Some((Feature::ParameterProperty, "private a".to_owned()))
    );
    assert_eq!(
        feature("class A { accessor a = 1 }"),
        Some((Feature::Accessor, "accessor a = 1".to_owned()))
    );
    assert_eq!(
        feature("@d class A {}"),
        Some((Feature::Decorator, "@d".to_owned()))
    );
    assert_eq!(
        feature("import a = require('a');"),
        Some((Feature::ImportEquals, "import a = require('a');".to_owned()))
    );
}

#[test]
fn svelte_refuses_the_namespace_around_an_import_equals_and_an_ambient_one_with_a_value() {
    let source_text = "namespace N { import A = require('m'); }";
    assert_eq!(
        svelte_feature(source_text),
        Some((Feature::NamespaceWithValues, source_text.to_owned()))
    );
    // Svelte 5.57.3 refuses these, though erasing their types leaves nothing.
    for source_text in [
        "declare namespace N { const a: number; }",
        "declare module 'm' { export const a: number; }",
        "declare global { const a: number; }",
    ] {
        assert_eq!(
            svelte_feature(source_text),
            Some((Feature::NamespaceWithValues, source_text.to_owned())),
            "{source_text}"
        );
        assert_eq!(feature(source_text), None, "{source_text}");
    }
}

#[test]
fn an_ambient_enum_is_erased_and_instantiates_its_namespace() {
    // TypeScript 6.0.3's `transpileModule` removes each, and keeps what follows.
    for (typescript, erased) in [
        (
            "declare enum E { A }\nexport const x = 1;",
            "export const x = 1;",
        ),
        (
            "declare const enum E { A }\nexport let E = 1;",
            "export let E = 1;",
        ),
        (
            "declare enum E { A }\nexport const x = E;",
            "export const x = E;",
        ),
        ("{ declare enum E { A } }\nlet x = 1;", "{} let x = 1;"),
        ("function f() { declare enum E { A } }", "function f() {}"),
        (
            "namespace N { declare namespace M { type T = 1; } }\nlet x = 1;",
            "let x = 1;",
        ),
    ] {
        assert_eq!(erasure_feature(typescript), None, "{typescript}");
        assert_eq!(erase(typescript), javascript(erased), "{typescript}");
    }
    // TypeScript emits a namespace that holds an enum or a value, `declare` or not, here or in a
    // nested namespace, with an empty body.
    for typescript in [
        "namespace N { declare enum E { A } }",
        "namespace N { export declare const enum E { A } }",
        "namespace N { declare const x: number; }",
        "namespace N { declare namespace M { enum E { A } } }",
    ] {
        assert_eq!(erasure_feature(typescript), None, "{typescript}");
        assert_eq!(
            emitted_file(typescript),
            emitted_file("\"use strict\";\nvar N;\n(function (N) {})(N || (N = {}));"),
            "{typescript}"
        );
    }
    // A caller that prints what is left, and Svelte 5.59.1's `remove_typescript_nodes`, refuse it.
    for find in [feature, svelte_feature] {
        assert_eq!(
            find("declare enum E { A }"),
            Some((Feature::Enum, "declare enum E { A }".to_owned()))
        );
    }
}

#[test]
fn a_namespace_whose_export_list_names_only_types_is_erased() {
    // TypeScript 6.0.3's `transpileModule` looks each name up around the list.
    for typescript in [
        "namespace N { type T = 1; export { T }; }\nexport const x = 1;",
        "type T = 1;\nnamespace N { export { T }; }\nexport const x = 1;",
        "namespace O { type T = 1; namespace N { export { T }; } }\nexport const x = 1;",
        "namespace M { export type Q = 1; }\nnamespace N { export { M }; }\nexport const x = 1;",
        "namespace N { export { T }; type T = 1; }\nexport const x = 1;",
        "function f() { type T = 1; namespace N { export { T }; } }\nexport const x = 1;",
    ] {
        assert_eq!(erasure_feature(typescript), None, "{typescript}");
        let erased = if typescript.starts_with("function") {
            "function f() {}\nexport const x = 1;"
        } else {
            "export const x = 1;"
        };
        assert_eq!(erase(typescript), javascript(erased), "{typescript}");
    }
    // It emits the namespace for a name that is a value or that no list declares, without the
    // list.
    for (typescript, javascript) in [
        (
            "namespace N { export { U }; }\nexport const x = 1;",
            "var N;\n(function (N) {})(N || (N = {}));\nexport const x = 1;",
        ),
        (
            "declare const v: number;\nnamespace N { export { v }; }",
            "\"use strict\";\nvar N;\n(function (N) {})(N || (N = {}));",
        ),
        (
            "namespace N { type T = 1; const T = 2; export { T }; }",
            "\"use strict\";\nvar N;\n(function (N) { const T = 2; })(N || (N = {}));",
        ),
        (
            "{ namespace N { export const a = 1; } }",
            "\"use strict\";\n{ let N; (function (N) { N.a = 1; })(N || (N = {})); }",
        ),
    ] {
        assert_eq!(erasure_feature(typescript), None, "{typescript}");
        assert_eq!(
            emitted_file(typescript),
            emitted_file(javascript),
            "{typescript}"
        );
    }
}

/// What the emit writes the file `written` as.
fn emitted_file(written: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, written, SourceType::ts()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    emit(&parsed.program)
}

#[test]
fn a_declare_accessor_is_erased_with_its_member() {
    // TypeScript 6.0.3's `transpileModule` emits `export class C { b = 1; }` and reports nothing.
    let source_text = "export class C { declare accessor a: number; b = 1; }";
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source_text, SourceType::ts()).parse();
    // oxc reports TS1243 and keeps the modifier, so erasure can take the member.
    assert_eq!(parsed.diagnostics.len(), 1);
    assert_eq!(first_erasure_feature(&parsed.program), None);
    let mut program = parsed.program;
    Strip::new(&allocator).visit_program(&mut program);
    assert_eq!(print(&program), javascript("export class C { b = 1; }"));
}

#[test]
fn the_semicolon_after_a_declare_function_with_a_body_stays() {
    // TypeScript 6.0.3's `transpileModule` emits `;` for each, and reports nothing.
    for source_text in ["declare function f() {};", "declare function f() {}\n;"] {
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, source_text, SourceType::ts()).parse();
        // oxc reports TS1183 for the body.
        assert_eq!(parsed.diagnostics.len(), 1, "{source_text}");
        assert_eq!(
            emit(&parsed.program),
            "\"use strict\";\n;\n",
            "{source_text}"
        );
    }
}

#[test]
fn the_erasure_refuses_what_a_default_export_holds_as_it_refuses_it_elsewhere() {
    // ts.compile refuses a parameter property, which it does not lower yet, wherever it stands.
    for (typescript, feature, at) in [
        (
            "export default class C { constructor(public r: number) {} }",
            Feature::ParameterProperty,
            "public r: number",
        ),
        (
            "export default class { constructor(private r: number) {} }",
            Feature::ParameterProperty,
            "private r: number",
        ),
        (
            "namespace N { export default class C { constructor(public r: number) {} } }",
            Feature::ParameterProperty,
            "public r: number",
        ),
    ] {
        assert_eq!(
            erasure_feature(typescript),
            Some((feature, at.to_owned())),
            "{typescript}"
        );
    }
    // It keeps an accessor, here as anywhere.
    for typescript in [
        "export default class C { m() {} }",
        "export default class C { accessor a = 1; }",
    ] {
        assert_eq!(erasure_feature(typescript), None, "{typescript}");
    }
    // Upstream keeps a default export as it is.
    assert_eq!(
        svelte_feature("export default class C { constructor(public r: number) {} }"),
        None
    );
}

/// An alias exported from below a namespace's body is a name of the namespace whose other reads
/// the lowering does not write through it, so the erasure refuses it.
#[test]
fn an_alias_exported_below_a_namespaces_body_is_refused() {
    for typescript in [
        "namespace N { { export import X = A.B; } }",
        "namespace N { if (A) export import X = A.B; }",
    ] {
        assert_eq!(
            erasure_feature(typescript),
            Some((Feature::ImportEquals, "export import X = A.B;".to_owned())),
            "{typescript}"
        );
    }
    for typescript in [
        "namespace N { export import X = A.B; }",
        "namespace N { { import X = A.B; } }",
        "namespace N { { export import type X = A.B; } }",
    ] {
        assert_eq!(erasure_feature(typescript), None, "{typescript}");
    }
}

#[test]
fn a_parameter_with_only_override_is_a_parameter_property() {
    // Svelte strips `override` and declares no field.
    assert_eq!(
        svelte_feature("class B {} class C extends B { constructor(override x) { super(); } }"),
        None
    );
    // TypeScript lowers it as it lowers one with `public` or `readonly`.
    for (typescript, at) in [
        (
            "class B {} class C extends B { constructor(override x) { super(); } }",
            "override x",
        ),
        (
            "class B {} class C extends B { constructor(override readonly x: T) { super(); } }",
            "override readonly x: T",
        ),
    ] {
        assert_eq!(
            erasure_feature(typescript),
            Some((Feature::ParameterProperty, at.to_owned())),
            "{typescript}"
        );
    }
}
