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
        "type undefined = 1;",
        "interface undefined {}",
        "export declare let await: number;",
        "export declare function await(): void;",
        "declare namespace N { class C { x = await f(); } }",
        "declare enum arguments { A }",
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
fn a_typescript_module_that_oxc_cannot_read_fails_where_typescript_reads_on() {
    // TypeScript 6.0.3 reads on past these errors, and its emit drops `keyof` (svelte compiles it)
    // or leaves text that svelte 5.59.1 rejects as "Unexpected token". See `DIVERGENCES.md`.
    for (source, message) in [
        ("let v: keyof;", "Unexpected token"),
        (
            "declare let enum: number;",
            "The keyword 'enum' is reserved",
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
