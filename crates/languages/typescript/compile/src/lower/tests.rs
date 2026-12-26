use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

/// `ts.compile`'s output for `written`.
fn emitted(written: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, written, SourceType::ts()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    crate::emit(&parsed.program)
}

/// Each pair is a file and TypeScript 6.0.3's `transpileModule` output for it (`ESNext`,
/// `verbatimModuleSyntax`).
fn assert_emits(cases: &[(&str, &str)]) {
    for (typescript, javascript) in cases {
        assert_eq!(emitted(typescript), emitted(javascript), "{typescript}");
    }
}

#[test]
fn a_namespace_assigns_its_exports_to_its_parameter_and_reads_them_through_it() {
    assert_emits(&[
        (
            "export namespace N { export const b = 1; }",
            "export var N; (function (N) { N.b = 1; })(N || (N = {}));",
        ),
        (
            "namespace N { export const a = 1, b = a + 1; export let c; c = 2; export var d = c; }",
            "'use strict'; var N; (function (N) { N.a = 1, N.b = N.a + 1; N.c = 2; N.d = N.c; })(N || (N = {}));",
        ),
        (
            "namespace N { export let a = 1; a++; ({ a } = o); for (a of []) {} }",
            "'use strict'; var N; (function (N) { N.a = 1; N.a++; ({ a: N.a } = o); for (N.a of []) {} })(N || (N = {}));",
        ),
        (
            "namespace N { export declare const a: number; export const b = { a }; }",
            "'use strict'; var N; (function (N) { N.b = { a: N.a }; })(N || (N = {}));",
        ),
        // A function, a class, an enum and a namespace keep their names, which the body reads.
        (
            "namespace N { export function f() { return a; } export const a = 1; export class K {} export enum E { X } export namespace M { export const q = a; } }",
            "'use strict'; var N; (function (N) { function f() { return N.a; } N.f = f; N.a = 1; class K {} N.K = K; let E; (function (E) { E[E['X'] = 0] = 'X'; })(E = N.E || (N.E = {})); let M; (function (M) { M.q = N.a; })(M = N.M || (N.M = {})); })(N || (N = {}));",
        ),
        (
            "namespace N { const a = 1; export function f() { return a; } }",
            "'use strict'; var N; (function (N) { const a = 1; function f() { return a; } N.f = f; })(N || (N = {}));",
        ),
    ]);
}

#[test]
fn a_namespace_drops_its_export_lists_and_writes_an_alias_as_a_variable() {
    assert_emits(&[
        (
            "namespace N { export import X = M.Y; const z = X; }",
            "'use strict'; var N; (function (N) { N.X = M.Y; const z = N.X; })(N || (N = {}));",
        ),
        (
            "namespace N { import X = M.Y; export const z = X; }",
            "'use strict'; var N; (function (N) { var X = M.Y; N.z = X; })(N || (N = {}));",
        ),
        (
            "namespace N { const v = 1; export { v }; } export const x = 1;",
            "var N; (function (N) { const v = 1; })(N || (N = {})); export const x = 1;",
        ),
    ]);
}

#[test]
fn a_namespace_is_declared_once_per_statement_list_with_var_only_in_the_file() {
    assert_emits(&[
        (
            "namespace N {} namespace N { export const a = 1; } namespace N { export const b = a; }",
            "'use strict'; var N; (function (N) { N.a = 1; })(N || (N = {})); (function (N) { N.b = N.a; })(N || (N = {}));",
        ),
        (
            "function f() {} namespace f { export const a = 1; }",
            "'use strict'; function f() {} (function (f) { f.a = 1; })(f || (f = {}));",
        ),
        (
            "enum E { A } namespace E { export const b = 1; }",
            "'use strict'; var E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {})); (function (E) { E.b = 1; })(E || (E = {}));",
        ),
        (
            "namespace A.B.C { export const x = 1; }",
            "'use strict'; var A; (function (A) { var B; (function (B) { var C; (function (C) { C.x = 1; })(C = B.C || (B.C = {})); })(B = A.B || (A.B = {})); })(A || (A = {}));",
        ),
        (
            "namespace N { namespace P { export const b = 1; } }",
            "'use strict'; var N; (function (N) { let P; (function (P) { P.b = 1; })(P || (P = {})); })(N || (N = {}));",
        ),
    ]);
}

#[test]
fn a_namespace_that_declares_its_own_name_inside_renames_its_parameter() {
    assert_emits(&[
        (
            "namespace N { export const N = 1; }",
            "'use strict'; var N; (function (N_1) { N_1.N = 1; })(N || (N = {}));",
        ),
        (
            "namespace N { function g() { const N = 1; } export const a = 1; }",
            "'use strict'; var N; (function (N_1) { function g() { const N = 1; } N_1.a = 1; })(N || (N = {}));",
        ),
        (
            "const N_1 = 0; namespace N { export const N = 1; }",
            "'use strict'; const N_1 = 0; var N; (function (N_2) { N_2.N = 1; })(N || (N = {}));",
        ),
    ]);
}

#[test]
fn an_enum_writes_each_value_its_members_evaluate_to() {
    assert_emits(&[
        (
            "enum E { A } export const x = E.A;",
            "var E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {})); export const x = E.A;",
        ),
        (
            "enum E { A, B = 5, C, D = 'd', F = 1 << 3, G = A | B, H = f(), I, J = `x${y}`, K = -1, L = 0/0, M = 1/0, N = -1/0, 'q-r' = 2 }",
            "'use strict'; var E; (function (E) { E[E['A'] = 0] = 'A'; E[E['B'] = 5] = 'B'; E[E['C'] = 6] = 'C'; E['D'] = 'd'; E[E['F'] = 8] = 'F'; E[E['G'] = 5] = 'G'; E[E['H'] = f()] = 'H'; E[E['I'] = void 0] = 'I'; E['J'] = `x${y}`; E[E['K'] = -1] = 'K'; E[E['L'] = NaN] = 'L'; E[E['M'] = Infinity] = 'M'; E[E['N'] = -Infinity] = 'N'; E[E['q-r'] = 2] = 'q-r'; })(E || (E = {}));",
        ),
        (
            "export enum E { A = 'a' + 'b', B = A.length }",
            "export var E; (function (E) { E['A'] = 'ab'; E[E['B'] = E.A.length] = 'B'; })(E || (E = {}));",
        ),
        (
            "const enum C { A, B }\nexport const x = C.A;",
            "var C; (function (C) { C[C['A'] = 0] = 'A'; C[C['B'] = 1] = 'B'; })(C || (C = {})); export const x = C.A;",
        ),
        (
            "declare enum D { A }\nenum E { A }\nenum E { B = A + 1 }",
            "'use strict'; var E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {})); (function (E) { E[E['B'] = 1] = 'B'; })(E || (E = {}));",
        ),
        (
            "function g() { enum E { A } return E.A; }",
            "'use strict'; function g() { let E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {})); return E.A; }",
        ),
        (
            "enum E { A = f(() => { const E = 1; return E; }) }",
            "'use strict'; var E; (function (E) { E[E['A'] = f(() => { const E = 1; return E; })] = 'A'; })(E || (E = {}));",
        ),
    ]);
}
