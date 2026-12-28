//! The errors in a `.svelte.ts` module that upstream never reads, since TypeScript's emit removes
//! the code they are in, and the errors in what the emit keeps, which acorn raises.

use super::*;

/// The first error of the module on both targets, as its code and the first line of its message;
/// a JavaScript syntax error, which oxc words, as its code alone.
fn first_error(source: &str) -> Option<(String, String)> {
    let [client, server] = [Target::Client, Target::Server].map(|target| {
        let output = output("a.svelte.ts", source, target);
        (output.diagnostics.first()).map(|d| {
            let message = d.message.lines().next().unwrap_or_default();
            let message = if d.code == "js_parse_error" {
                ""
            } else {
                message
            };
            (d.code.to_string(), message.to_owned())
        })
    });
    assert_eq!(client, server, "{source:?}");
    client
}

#[test]
fn a_typescript_module_reports_no_error_in_what_its_emit_removes() {
    // TypeScript 6.0.3's emit, then svelte 5.59.1's `compileModule`, compiles each.
    for source in [
        "declare class C { x = 1 }",
        "declare abstract class C { abstract x = 1 }",
        "abstract class C { abstract x = 1 }",
        "abstract class C { abstract 'x' = 1 }",
        "abstract class C { static abstract x = 1 }",
        "abstract class C { abstract #x = 1 }",
        "declare class undefined {}",
        "class any {}",
        "class never {}",
        "interface unknown {}",
        "type object = 1;",
        "function f<symbol>() {}",
        "enum any { A }\nexport const z = 1;",
        "type undefined = 1;",
        "interface undefined {}",
        "export declare let await: number;",
        "export declare function await(): void;",
        "declare namespace N { class C { x = await f(); } }",
        "declare enum arguments { A }",
        "declare let await: number;",
        "declare function f(await: number): void;",
        "export function f(a: number): void;\nexport function f(a: unknown) {}",
        "export interface A {}\nexport const A = 1;",
        "export type { B as A } from \"b\";\nexport const A = 1;",
        "export default function f();\nexport default function f(...args: any[]) {}",
        "export default interface I {}\nexport default 1;",
        "async function f() { var v: await; }",
        "function f(x: yield) {}",
        "function f<await>() {}",
        "let v = [] as Array<await>;",
        "export class C { declare accessor a: number; }",
        // svelte 5.62.0 compiles each.
        "import type A = B.C;",
        "export import type A = B.C;",
        // svelte 5.63.0 compiles each, as the emit drops the alias and keeps the namespace.
        "namespace N { export import type A = B.C; }",
        "namespace N { export import type A = require(\"x\"); }",
        // svelte 5.63.0 compiles each, as the emit drops the member with its decorator.
        "export class C { @d m(): void; m() {} }",
        "export abstract class C { @d abstract m(): void; }",
        // svelte 5.63.0 compiles each, as the emit leaves an empty statement or lowers the enum.
        "if (1) type K = 1;",
        "while (0) interface I {}",
        "l: declare let x;",
        "if (1) declare namespace N {}",
        "if (1) declare module \"m\" {}",
        "if (1) enum E {}",
        // svelte 5.63.0 compiles each, as the emit drops the ambient class and keeps the
        // namespace it instantiates.
        "namespace N { declare class C { x = 1 } }",
        "export namespace N { declare class C { x = 1 } }",
        "namespace N { export declare class C { x = 1 } }",
        "namespace N.M { declare class C { x = 1 } }",
        "namespace N { namespace M { declare class C { x = 1 } } }",
        "namespace N { declare class C { x = 1 } export const a = 1; }",
        // svelte 5.63.0 compiles each, as the emit drops the ambient declaration that holds the
        // error.
        "namespace N { declare class C { x = await f(); } }",
        "namespace N { export declare class C { x = await f(); } export const k = 1; }",
        "namespace N { declare function f() { return await 1; } export const k = 1; }",
        "namespace N { declare class C { #a; #a; } }",
        "namespace N { declare class C { m() { let a; let a; } } export const k = 1; }",
        "namespace N { declare class C { constructor() { super(); } } export const k = 1; }",
        "namespace N { declare let a; let a = 1; }",
        "namespace N { declare class C {} class C {} export const k = 1; }",
        "namespace N { declare module D { export let a; export let a; } }",
        "namespace N { declare namespace M { let arguments; } export const k = 1; }",
        "namespace N { export namespace M { declare class C { #a; #a; } export const q = 1; } }",
        // svelte 5.63.0 compiles each, as the emit merges the namespace into what came before.
        "class C {} namespace C { export const a = 1; }",
        "function f() {} namespace f { export const a = 1; }",
        "enum E { A } namespace E { export const a = 1; }",
        "namespace N { export const a = 1; } namespace N { export const b = 1; }",
        "namespace O { class N {} namespace N { export const a = 1; } }",
        "namespace N { export const f = async () => await 1; }",
        "namespace N { export async function f() { await 1; } }",
        // Only TypeScript's checker refuses a `global` block without `declare`.
        "global { const a = 1; }",
        "global { interface X {} }",
        "const a = await 1;\nnamespace N { export const b = 1; }",
        "namespace N { export async function f() { for await (const x of []) {} } }",
        "declare const y: any;\nfor await (const x of y) {}\nnamespace N { export const b = 1; }",
        // The emit declares an enum or a namespace with `var`, which a `var` may repeat.
        "const enum E { A } namespace E { export const a = 1; }",
        "namespace E { export const a = 1; } const enum E { A }",
        "var N; namespace N { export const a = 1; }",
        "namespace N { export const a = 1; } var N;",
        "enum E { A } var E;",
    ] {
        assert_eq!(first_error(source), None, "{source:?}");
    }
}

#[test]
fn a_typescript_module_reports_an_error_in_what_its_emit_keeps() {
    // svelte 5.59.1's `compileModule` of TypeScript 6.0.3's emit raises each.
    for (source, message) in [
        ("let a; let a;", "Identifier 'a' has already been declared"),
        (
            "namespace N { declare class C { x = 1 } let a; let a; }",
            "Identifier 'a' has already been declared",
        ),
        // The emit keeps an export assignment in a namespace, which acorn refuses.
        (
            "namespace M { declare class C { x = 1 } export = A; }",
            "'import' and 'export' may only appear at the top level",
        ),
        (
            "declare namespace N {} let a = 1; let a = 2;",
            "Identifier 'a' has already been declared",
        ),
        ("break;", "Unsyntactic break"),
        (
            "new.target;",
            "'new.target' can only be used in functions and class static block",
        ),
        ("const x;", "Unexpected token"),
        (
            "x?.y = 1;",
            "Optional chaining cannot appear in left-hand side",
        ),
        (
            "class C { constructor() {} constructor() {} }",
            "Duplicate constructor in the same class",
        ),
        (
            "abstract class C { abstract m(): void; m(a, a) {} }",
            "Argument name clash",
        ),
        (
            "class C { x = await f(); }",
            "Cannot use keyword 'await' outside an async function",
        ),
        // svelte reads the emit as a module, so a module's rules hold without an import or an
        // export too.
        (
            "let await: number = 1;",
            "Cannot use keyword 'await' outside an async function",
        ),
        (
            "const x = 1;\nclass await {}",
            "Cannot use keyword 'await' outside an async function",
        ),
        ("let yield: number = 1;", "The keyword 'yield' is reserved"),
        (
            "let package: string = \"x\";",
            "The keyword 'package' is reserved",
        ),
        (
            "let implements: string = \"x\";",
            "The keyword 'implements' is reserved",
        ),
        (
            "let x: number = 1; delete x;",
            "Deleting local variable in strict mode",
        ),
        // oxc's parser checks no duplicate export in TypeScript.
        (
            "export const a = 1; const b = 2; export { b as a };",
            "Duplicate export 'a'",
        ),
        (
            "declare const a: number; export { a }; export const a = 1;",
            "Duplicate export 'a'",
        ),
        // The emit writes the alias as `export var A = B.C;`.
        (
            "export import A = B.C; export { A };",
            "Duplicate export 'A'",
        ),
        // svelte 5.63.0: the emit keeps a class as a statement's body, as JavaScript.
        ("if (1) abstract class A {}", "Unexpected token"),
    ] {
        let expected = Some(("js_parse_error".to_owned(), String::new()));
        assert_eq!(
            first_error(source),
            expected,
            "{source:?}: svelte says {message}"
        );
    }
    // An error beside an erased member of the same class. svelte 5.59.1 words it "getter should
    // have no params", which rsvelte does not, in a `.svelte.js` module either.
    let source = "export class A { declare z: number; get x(a: number) { return a; } }";
    let code = first_error(source).map(|(code, _)| code);
    assert_eq!(code.as_deref(), Some("js_parse_error"), "{source:?}");
}

#[test]
fn a_lowered_namespace_reports_what_acorn_raises_in_its_emit() {
    for (source, message) in [
        // svelte 5.63.0 raises each: a namespace's body is a function in the emit, which
        // declares the namespace with `var` at the top level and `let` elsewhere.
        (
            "namespace N { export const a = await 1; }",
            "Cannot use keyword 'await' outside an async function",
        ),
        (
            "namespace N { namespace M { const a = await 1; } }",
            "Cannot use keyword 'await' outside an async function",
        ),
        (
            "namespace N { declare class C { x = await f(); } const z = await 1; }",
            "Cannot use keyword 'await' outside an async function",
        ),
        (
            "namespace C { export const a = 1; } class C {}",
            "Identifier 'C' has already been declared",
        ),
        (
            "namespace f { export const a = 1; } function f() {}",
            "Identifier 'f' has already been declared",
        ),
        (
            "namespace N { export const a = 1; } namespace N { export const b = 1; } class N {}",
            "Identifier 'N' has already been declared",
        ),
        (
            "namespace O { namespace N { export const a = 1; } function N() {} }",
            "Identifier 'N' has already been declared",
        ),
        (
            "import N from 'x'; namespace N { export const a = 1; }",
            "Identifier 'N' has already been declared",
        ),
        (
            "declare const y: any;\nnamespace N { for await (const x of y) {} }",
            "Unexpected token",
        ),
        (
            "declare const y: any;\nnamespace N { L: for await (const x of y) {} }",
            "Unexpected token",
        ),
        (
            "declare const y: any;\nnamespace N { if (y) { for await (const x of y) {} } }",
            "Unexpected token",
        ),
        (
            "declare const y: any;\nnamespace N { await using x = y; }",
            "Cannot use keyword 'await' outside an async function",
        ),
        (
            "enum E { A = await 1 }",
            "Cannot use keyword 'await' outside an async function",
        ),
        // The emit declares an enum or a namespace with `let` in a block.
        (
            "{ var N; namespace N { export const a = 1; } }",
            "Identifier 'N' has already been declared",
        ),
        (
            "enum E { A } let E = 1;",
            "Identifier 'E' has already been declared",
        ),
    ] {
        let expected = Some(("js_parse_error".to_owned(), String::new()));
        assert_eq!(
            first_error(source),
            expected,
            "{source:?}: svelte says {message}"
        );
    }
}

#[test]
fn a_typescript_module_that_oxc_cannot_read_fails_where_typescript_reads_on() {
    // TypeScript 6.0.3 reads on past these errors, and its emit drops `keyof` (svelte compiles it)
    // or leaves text that svelte 5.59.1 rejects as "Unexpected token". See `DIVERGENCES.md`.
    for (source, message) in [
        ("let v: keyof;", "Unexpected token"),
        (
            "declare let enum: number;",
            "The keyword 'enum' is reserved",
        ),
        // TypeScript reads `<!-- x` as `--x`, which svelte 5.62.0 compiles.
        ("const a = 1;\n<!-- x\n", "compiles"),
    ] {
        let expected = Some(("js_parse_error".to_owned(), String::new()));
        assert_eq!(
            first_error(source),
            expected,
            "{source:?}: svelte says {message}"
        );
    }
}

#[test]
fn a_typescript_module_rejects_the_decorators_and_accessors_its_emit_keeps() {
    // TypeScript 6.0.3's emit keeps them, and svelte 5.62.0's acorn does not read them.
    let rejected = Some(("js_parse_error".to_owned(), String::new()));
    for source in [
        "export class C { accessor a = 1; }",
        "export class C { static accessor a = 1; }",
        "function d(a: any, b: any) {}\nexport class C { @d m() {} }",
        "function d(a: any, b: any) {}\nexport class C { m(@d a: number) {} }",
        "function d(a: any) {}\n@d export class C {}",
    ] {
        assert_eq!(first_error(source), rejected, "{source:?}");
    }
    // The emit drops these.
    for source in [
        "export abstract class C { abstract accessor a: number; }",
        "declare class D { accessor a: number; }\nexport const x = 1;",
        "function d(a: any, b: any) {}\nexport class C { @d constructor() {} }",
        "function d(a: any, b: any) {}\nexport class C { @d m(): void; m() {} }",
    ] {
        assert_eq!(first_error(source), None, "{source:?}");
    }
}

#[test]
fn a_typescript_module_keeps_what_its_emit_keeps_past_a_modifier_error() {
    // TypeScript 6.0.3's emit, then svelte 5.63.0's `compileModule`, keeps each method or property.
    for (source, kept) in [
        (
            "class C { constructor(public static x: number) {} }",
            "this.x = x",
        ),
        ("class C { declare m() {} }", "m() {}"),
        ("abstract class C { abstract m() {} }", "m() {}"),
        (
            "abstract class C { abstract get g() { return 1; } }",
            "get g()",
        ),
        ("abstract class C { abstract set s(v) {} }", "set s(v)"),
        (
            "abstract class C { abstract #m() {} n() { this.#m(); } }",
            "#m() {}",
        ),
        (
            "abstract class C { abstract constructor() {} }",
            "constructor() {}",
        ),
        (
            "class C { constructor(public { a }) {} }",
            "constructor({ a })",
        ),
        (
            "class C { constructor(readonly [a] = []) {} }",
            "constructor([a] = [])",
        ),
    ] {
        assert_eq!(first_error(source), None, "{source:?}");
        let compiled = compile("a.svelte.ts", source, Target::Client);
        assert!(compiled.contains(kept), "{source:?}: {compiled}");
    }
}

#[test]
fn a_parameter_property_declares_its_field_before_the_class_members() {
    // TypeScript 6.0.3's emit writes `x;` first, then svelte 5.63.0's `compileModule` reads it.
    let duplicate = Some((
        "duplicate_class_field".to_owned(),
        "`x` has already been declared".to_owned(),
    ));
    for source in [
        "export class C { constructor(public x: number) {} x: number; }",
        "export class C { x: number; constructor(public x: number) {} }",
        "export class C { constructor(readonly x: number) {} x() {} }",
        "export class C { get x() { return 1; } constructor(private x: number) {} }",
    ] {
        assert_eq!(first_error(source), duplicate, "{source:?}");
    }
    for source in [
        "export class C { a = 1; constructor(public x: number) {} b; }",
        "export class C { constructor(x: number) {} x: number; }",
    ] {
        assert_eq!(first_error(source), None, "{source:?}");
    }
}

#[test]
fn an_import_of_a_module_below_the_top_level_stays_for_acorn_to_refuse() {
    // TypeScript 6.0.3's emit keeps each as it is, and svelte 5.63.0 then refuses it.
    for source in [
        "{ import X = require('y'); console.log(X); }",
        "function f() { import X = require('y'); }",
        "if (1) { import X = require('y'); }",
    ] {
        let error = Some(("js_parse_error".to_owned(), String::new()));
        assert_eq!(first_error(source), error, "{source:?}");
    }
    // At the top level and in a namespace, the emit removes it.
    for source in [
        "import X = require('y');",
        "namespace N { import X = require('y'); }",
    ] {
        assert_eq!(first_error(source), None, "{source:?}");
    }
}

#[test]
fn a_global_block_with_values_declares_global_as_a_namespace_would() {
    // TypeScript 6.0.3's emit declares it with `var` at the top level and `let` elsewhere, which
    // svelte 5.63.0's `compileModule` refuses where a binding of `global` is in that scope.
    for source in [
        "let global: any = {}; global { export const a = 7; }",
        "global { export const a = 7; } const global = 1;",
        "namespace N { var global = 1; global { export const a = 7; } }",
        "global { export const a = 7; } class global {}",
        "{ var global: any = {}; global { export const a = 7; } }",
        "try {} catch (global) { global { export const a = 1; } }",
        "function f(global: any) { global { export const a = 1; } }",
        "function f() { global { export const a = 1; } { var global = 1; } }",
    ] {
        // svelte says "Identifier 'global' has already been declared".
        let expected = Some(("js_parse_error".to_owned(), String::new()));
        assert_eq!(first_error(source), expected, "{source:?}");
    }
    // A merge into a class before it, or a binding outside its scope, declares nothing twice.
    for source in [
        "var global: any = {}; global { export const a = 7; }",
        "class global {} global { export const a = 7; }",
        "var global: any = {}; { global { export const a = 7; } }",
        "{ var global: any = {}; } { global { export const a = 7; } }",
        "try {} catch (global) { { global { export const a = 1; } } }",
        "function f(global: any) { { global { export const a = 1; } } }",
        "let global: any = {}; global { interface X {} }",
        "let global: any = {}; declare global { const a: number; }",
    ] {
        assert_eq!(first_error(source), None, "{source:?}");
    }
}
