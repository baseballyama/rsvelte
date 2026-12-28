use oxc_allocator::Allocator;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::SourceType;

/// `ts.compile`'s output for `written`.
fn emitted(written: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, written, SourceType::ts()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    crate::emit(&parsed.program)
}

/// `ts.compile`'s output for `written`, whose only errors are of an alias or an export below the
/// top level of a namespace, which only TypeScript's checker reports.
fn emitted_below_the_top_level(written: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, written, SourceType::ts()).parse();
    for diagnostic in &parsed.diagnostics {
        let message = diagnostic.message.as_ref();
        assert!(
            message.ends_with("can only be used at the top level of a module"),
            "{message}"
        );
    }
    crate::emit(&parsed.program)
}

/// TypeScript's output, through the same printer and nothing else, since the printer lays code
/// out in its own way.
fn printed(javascript: &str) -> String {
    let allocator = Allocator::default();
    let options = ParseOptions {
        preserve_parens: true,
        ..ParseOptions::default()
    };
    let parsed = Parser::new(&allocator, javascript, SourceType::mjs())
        .with_options(options)
        .parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    crate::print::print_with_parentheses(&parsed.program)
}

/// Each pair is a file and TypeScript 6.0.3's `transpileModule` output for it (`ESNext`,
/// `verbatimModuleSyntax`).
fn assert_emits(cases: &[(&str, &str)]) {
    for (typescript, javascript) in cases {
        assert_eq!(emitted(typescript), printed(javascript), "{typescript}");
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
            "\"use strict\"; var N; (function (N) { N.a = 1, N.b = N.a + 1; N.c = 2; N.d = N.c; \
                })(N || (N = {}));",
        ),
        (
            "namespace N { export let a = 1; a++; ({ a } = o); for (a of []) {} }",
            "\"use strict\"; var N; (function (N) { N.a = 1; N.a++; ({ a: N.a } = o); for (N.a of \
                []) {} })(N || (N = {}));",
        ),
        (
            "namespace N { export declare const a: number; export const b = { a }; }",
            "\"use strict\"; var N; (function (N) { N.b = { a: N.a }; })(N || (N = {}));",
        ),
        // A function, a class, an enum and a namespace keep their names, which the body reads.
        (
            "namespace N { export function f() { return a; } export const a = 1; export class K \
                {} export enum E { X } export namespace M { export const q = a; } }",
            "\"use strict\"; var N; (function (N) { function f() { return N.a; } N.f = f; N.a = 1; \
                class K {} N.K = K; let E; (function (E) { E[E['X'] = 0] = 'X'; })(E = N.E || \
                (N.E = {})); let M; (function (M) { M.q = N.a; })(M = N.M || (N.M = {})); })(N || \
                (N = {}));",
        ),
        (
            "namespace N { const a = 1; export function f() { return a; } }",
            "\"use strict\"; var N; (function (N) { const a = 1; function f() { return a; } N.f = \
                f; })(N || (N = {}));",
        ),
    ]);
}

#[test]
fn a_namespace_drops_its_export_lists_and_writes_an_alias_as_a_variable() {
    assert_emits(&[
        (
            "namespace N { export import X = M.Y; const z = X; }",
            "\"use strict\"; var N; (function (N) { N.X = M.Y; const z = N.X; })(N || (N = {}));",
        ),
        (
            "namespace N { import X = M.Y; export const z = X; }",
            "\"use strict\"; var N; (function (N) { var X = M.Y; N.z = X; })(N || (N = {}));",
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
            "namespace N {} namespace N { export const a = 1; } namespace N { export const b = a; \
                }",
            "\"use strict\"; \
             var N; (function (N) { N.a = 1; })(N || (N = {})); (function (N) { N.b \
                = N.a; })(N || (N = {}));",
        ),
        (
            "function f() {} namespace f { export const a = 1; }",
            "\"use strict\"; function f() {} (function (f) { f.a = 1; })(f || (f = {}));",
        ),
        (
            "enum E { A } namespace E { export const b = 1; }",
            "\"use strict\"; var E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {})); \
                (function (E) { E.b = 1; })(E || (E = {}));",
        ),
        (
            "namespace A.B.C { export const x = 1; }",
            "\"use strict\"; var A; (function (A) { var B; (function (B) { var C; (function (C) { \
                C.x = 1; })(C = B.C || (B.C = {})); })(B = A.B || (A.B = {})); })(A || (A = {}));",
        ),
        (
            "namespace N { namespace P { export const b = 1; } }",
            "\"use strict\"; var N; (function (N) { let P; (function (P) { P.b = 1; })(P || (P = \
                {})); })(N || (N = {}));",
        ),
    ]);
}

#[test]
fn a_namespace_that_declares_its_own_name_inside_renames_its_parameter() {
    assert_emits(&[
        (
            "namespace N { export const N = 1; }",
            "\"use strict\"; var N; (function (N_1) { N_1.N = 1; })(N || (N = {}));",
        ),
        (
            "namespace N { function g() { const N = 1; } export const a = 1; }",
            "\"use strict\"; \
             var N; (function (N_1) { function g() { const N = 1; } N_1.a = 1; })(N \
                || (N = {}));",
        ),
        (
            "const N_1 = 0; namespace N { export const N = 1; }",
            "\"use strict\"; const N_1 = 0; var N; (function (N_2) { N_2.N = 1; })(N || (N = {}));",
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
            "enum E { A, B = 5, C, D = 'd', F = 1 << 3, G = A | B, H = f(), I, J = `x${y}`, K = \
                -1, L = 0/0, M = 1/0, N = -1/0, 'q-r' = 2 }",
            "\"use strict\"; var E; (function (E) { E[E['A'] = 0] = 'A'; E[E['B'] = 5] = 'B'; \
                E[E['C'] = 6] = 'C'; E['D'] = 'd'; E[E['F'] = 8] = 'F'; E[E['G'] = 5] = 'G'; \
                E[E['H'] = f()] = 'H'; E[E['I'] = void 0] = 'I'; E['J'] = `x${y}`; E[E['K'] = -1] \
                = 'K'; E[E['L'] = NaN] = 'L'; E[E['M'] = Infinity] = 'M'; E[E['N'] = -Infinity] = \
                'N'; E[E['q-r'] = 2] = 'q-r'; })(E || (E = {}));",
        ),
        (
            "export enum E { A = 'a' + 'b', B = A.length }",
            "export var E; (function (E) { E['A'] = 'ab'; E[E['B'] = E.A.length] = 'B'; })(E || \
                (E = {}));",
        ),
        (
            "const enum C { A, B }\nexport const x = C.A;",
            "var C; (function (C) { C[C['A'] = 0] = 'A'; C[C['B'] = 1] = 'B'; })(C || (C = {})); \
                export const x = C.A;",
        ),
        (
            "declare enum D { A }\nenum E { A }\nenum E { B = A + 1 }",
            "\"use strict\"; var E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {})); \
                (function (E) { E[E['B'] = 1] = 'B'; })(E || (E = {}));",
        ),
        (
            "function g() { enum E { A } return E.A; }",
            "\"use strict\"; function g() { let E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E \
                = {})); return E.A; }",
        ),
        (
            "enum E { A = f(() => { const E = 1; return E; }) }",
            "\"use strict\"; \
             var E; (function (E) { E[E['A'] = f(() => { const E = 1; return E; })] \
                = 'A'; })(E || (E = {}));",
        ),
    ]);
}

#[test]
fn an_enum_member_reads_a_constant_and_the_next_one_counts_on_from_it() {
    assert_emits(&[
        (
            "const a = 1; export enum E { A = a, B }",
            "const a = 1; export var E; (function (E) { E[E['A'] = 1] = 'A'; E[E['B'] = 2] = 'B'; \
                })(E || (E = {}));",
        ),
        (
            "namespace N { export const k = 2; export enum E { A = k, B } }",
            "\"use strict\"; \
             var N; (function (N) { N.k = 2; let E; (function (E) { E[E['A'] = 2] = \
                'A'; E[E['B'] = 3] = 'B'; })(E = N.E || (N.E = {})); })(N || (N = {}));",
        ),
        (
            "const s = 'x'; export enum E { A = s }",
            "const s = 'x'; export var E; (function (E) { E['A'] = 'x'; })(E || (E = {}));",
        ),
        (
            "const s = 'x'; export enum E { A = s + 1, B = `${s}y`, C = s.length }",
            "const s = 'x'; export var E; (function (E) { E['A'] = 'x1'; E['B'] = 'xy'; \
                E[E['C'] = s.length] = 'C'; })(E || (E = {}));",
        ),
        (
            "enum F { X = 3 } const c = F.X + 1; enum E { A = c, B = F['X'] * 2, C }",
            "\"use strict\"; \
             var F; (function (F) { F[F['X'] = 3] = 'X'; })(F || (F = {})); const c \
                = F.X + 1; var E; (function (E) { E[E['A'] = 4] = 'A'; E[E['B'] = 6] = 'B'; \
                E[E['C'] = 7] = 'C'; })(E || (E = {}));",
        ),
        // A typed constant, a `let` and one declared after the enum are not read.
        (
            "const a: number = 1; enum E { A = a, B }",
            "\"use strict\"; const a = 1; var E; (function (E) { E[E['A'] = a] = 'A'; \
                E[E['B'] = void 0] = 'B'; })(E || (E = {}));",
        ),
        (
            "let a = 1; enum E { A = a, B }",
            "\"use strict\"; \
             let a = 1; var E; (function (E) { E[E['A'] = a] = 'A'; E[E['B'] = void \
                0] = 'B'; })(E || (E = {}));",
        ),
        (
            "enum E { A = b, B } const b = 1;",
            "\"use strict\"; var E; (function (E) { E[E['A'] = b] = 'A'; E[E['B'] = void 0] = 'B'; \
                })(E || (E = {})); const b = 1;",
        ),
    ]);
}

#[test]
fn an_enum_member_evaluates_as_javascript_computes() {
    assert_emits(&[
        (
            "enum E { A = 1 << 31, B = ~0, C = -0, D = 2 ** 0.5, E = 7 % -3, F = 0 * -1 }",
            "\"use strict\"; \
             var E; (function (E) { E[E['A'] = -2147483648] = 'A'; E[E['B'] = -1] = \
                'B'; E[E['C'] = 0] = 'C'; E[E['D'] = 1.4142135623730951] = 'D'; E[E['E'] = 1] = \
                'E'; E[E['F'] = 0] = 'F'; })(E || (E = {}));",
        ),
        (
            "enum E { A = 'a' + 1.5, B = 'b' + 1e21, C = `c${1}d${'e'}` }",
            "\"use strict\"; var E; (function (E) { E['A'] = 'a1.5'; E['B'] = 'b1e+21'; E['C'] = \
                'c1de'; })(E || (E = {}));",
        ),
    ]);
}

#[test]
fn a_merged_namespace_reads_through_its_object_only_what_another_declaration_exports_as_a_value() {
    assert_emits(&[
        (
            "const T = 5; namespace N { export type T = 1; export const v = 1; } namespace N { \
                console.log(T, v); }",
            "\"use strict\"; const T = 5; var N; (function (N) { N.v = 1; })(N || (N = {})); \
                (function (N) { console.log(T, N.v); })(N || (N = {}));",
        ),
        (
            "const I = 5; namespace N { export interface I {} } namespace N { console.log(I); }",
            "\"use strict\"; \
             const I = 5; var N; (function (N) { console.log(I); })(N || (N = {}));",
        ),
    ]);
}

#[test]
fn a_namespace_keeps_its_name_beside_a_name_that_is_no_local_of_it() {
    assert_emits(&[
        (
            "namespace N { export const f = function N() {}; }",
            "\"use strict\"; var N; (function (N) { N.f = function N() {}; })(N || (N = {}));",
        ),
        (
            "namespace N { export const c = class N {}; }",
            "\"use strict\"; var N; (function (N) { N.c = class N {}; })(N || (N = {}));",
        ),
        (
            "namespace N { enum E { N } export const v = E.N; }",
            "\"use strict\"; \
             var N; (function (N) { let E; (function (E) { E[E['N'] = 0] = 'N'; })(E \
                || (E = {})); N.v = E.N; })(N || (N = {}));",
        ),
        (
            "namespace N_ { const N_ = 1; }",
            "\"use strict\"; var N_; (function (N_1) { const N_ = 1; })(N_ || (N_ = {}));",
        ),
    ]);
}

/// TypeScript flattens an exported destructuring, assigning each name to the object as it reads
/// it, so a default reads what the namespace exports by then.
#[test]
fn an_exported_destructuring_reads_what_its_namespace_exports() {
    assert_eq!(
        emitted(
            "namespace N { export const v = 1; export const { a = v, [v]: b = v } = {} as any; }"
        ),
        printed(
            "\"use strict\"; var N; (function (N) { var _a, _b, _c, _d; N.v = 1; _a = {}, _b = \
                _a.a, N.a = _b === void 0 ? N.v : _b, _c = N.v, _d = _a[_c], N.b = _d === void 0 \
                ? N.v : _d; })(N || (N = {}));"
        ),
    );
}

#[test]
fn an_enum_member_reads_a_constant_as_typescript_resolves_its_name() {
    assert_emits(&[
        // A function runs later, so a constant declared after it is read.
        (
            "export function f() { enum E { A = c, B } return E; }\nconst c = 1;",
            "export function f() { let E; (function (E) { E[E['A'] = 1] = 'A'; E[E['B'] = 2] = \
                'B'; })(E || (E = {})); return E; } const c = 1;",
        ),
        // Another declaration of a merged namespace exports it, before a name outside.
        (
            "const k = 9; namespace M { export const k = 3; }\nnamespace M { export enum E { A = \
                k, B } }",
            "\"use strict\"; const k = 9; var M; (function (M) { M.k = 3; })(M || (M = {})); \
                (function (M) { let E; (function (E) { E[E['A'] = 3] = 'A'; E[E['B'] = 4] = 'B'; \
                })(E = M.E || (M.E = {})); })(M || (M = {}));",
        ),
        // What it does not export stays its own.
        (
            "namespace M { const k = 3; }\nnamespace M { export enum E { A = k, B } }",
            "\"use strict\"; \
             var M; (function (M) { const k = 3; })(M || (M = {})); (function (M) { \
                let E; (function (E) { E[E['A'] = k] = 'A'; E[E['B'] = void 0] = 'B'; })(E = M.E \
                || (M.E = {})); })(M || (M = {}));",
        ),
    ]);
}

#[test]
fn an_enum_member_reads_a_later_constant_only_from_code_that_runs_later() {
    assert_emits(&[
        // A function called where it is written runs before the constant is declared.
        (
            "export const g = (() => { enum E { A = c, B } return E; })();\nconst c = 1;",
            "export const g = (() => { let E; (function (E) { E[E['A'] = c] = 'A'; E[E['B'] = \
                void 0] = 'B'; })(E || (E = {})); return E; })(); const c = 1;",
        ),
        (
            "export class K { static { enum E { A = c, B } } }\nconst c = 1;",
            "export class K { static { let E; (function (E) { E[E['A'] = c] = 'A'; E[E['B'] = \
                void 0] = 'B'; })(E || (E = {})); } } const c = 1;",
        ),
        // An instance property's initializer runs when the class is constructed.
        (
            "export class K { x = (() => { enum E { A = c, B } return E; })(); }\nconst c = 1;",
            "export class K { x = (() => { let E; (function (E) { E[E['A'] = 1] = 'A'; E[E['B'] \
                = 2] = 'B'; })(E || (E = {})); return E; })(); } const c = 1;",
        ),
        // A function that the called one returns runs later.
        (
            "export const g = (() => () => { enum E { A = c, B } return E; })();\nconst c = 1;",
            "export const g = (() => () => { let E; (function (E) { E[E['A'] = 1] = 'A'; \
                E[E['B'] = 2] = 'B'; })(E || (E = {})); return E; })(); const c = 1;",
        ),
    ]);
}

/// The scope that the lowering's scoping declares `name` in, by the flags of it and of each
/// scope around it.
fn declared_in(written: &str, name: &str) -> Vec<oxc_syntax::scope::ScopeFlags> {
    let allocator = Allocator::default();
    let mut program = Parser::new(&allocator, written, SourceType::ts())
        .parse()
        .program;
    let scoping = super::lower(&allocator, &mut program).expect("an enum is lowered");
    let symbol = (scoping.symbol_ids())
        .find(|&symbol| scoping.symbol_name(symbol) == name)
        .expect("the name is declared");
    let scope = scoping.symbol_scope_id(symbol);
    let flags = scoping.scope_ancestors(scope);
    flags.map(|scope| scoping.scope_flags(scope)).collect()
}

#[test]
fn an_enum_that_is_a_statement_body_is_declared_where_its_declaration_hoists_to() {
    use oxc_syntax::scope::ScopeFlags;
    // `var A` in the block leaves the name in the program.
    assert_eq!(
        declared_in("if (1) const enum A {}", "A"),
        [ScopeFlags::Top]
    );
    // `let A` in the block declares it there.
    assert_eq!(
        declared_in("function f() { if (1) const enum A {} }", "A"),
        [ScopeFlags::empty(), ScopeFlags::Function, ScopeFlags::Top]
    );
}

#[test]
fn a_merged_declaration_keeps_the_comment_before_it_on_its_call() {
    assert_emits(&[
        (
            "namespace N { export const a = 1; }\n// before\nnamespace N { export const b = 2; }\n",
            "\"use strict\";\nvar N;\n(function (N) {\n    N.a = 1;\n})(N || (N = {}));\n// \
             before\n(function (N) {\n    N.b = 2;\n})(N || (N = {}));\n",
        ),
        (
            "enum E { A }\n// before\nenum E { B = 2 }\n",
            "\"use strict\";\nvar E;\n(function (E) {\n    E[E[\"A\"] = 0] = \"A\";\n})(E || (E = \
             {}));\n// before\n(function (E) {\n    E[E[\"B\"] = 2] = \"B\";\n})(E || (E = {}));\n",
        ),
    ]);
}

#[test]
fn an_enum_or_a_namespace_drops_the_comments_its_function_has_no_place_for() {
    let enum_a = "\"use strict\"; var E; (function (E) { E[E['A'] = 0] = 'A'; })(E || (E = {}));";
    let namespace = "\"use strict\"; var N; (function (N) { N.x = 1; })(N || (N = {}));";
    let dotted = "\"use strict\"; var A; (function (A) { var B; (function (B) { B.x = 1; })(B = \
                  A.B || (A.B = {})); })(A || (A = {}));";
    assert_emits(&[
        // Between the name and the body.
        ("enum E /* h */ { A }\n", enum_a),
        ("enum E\n// c\n{ A }\n", enum_a),
        ("namespace N /* h */ { export const x = 1; }\n", namespace),
        (
            "namespace N\r\n/* c */\r\n{ export const x = 1; }\r\n",
            namespace,
        ),
        ("namespace A /* h */ .B { export const x = 1; }\n", dotted),
        ("namespace A.B /* h */ { export const x = 1; }\n", dotted),
        // On the line of the `{`.
        (
            "enum E { /* only */ }\n",
            "\"use strict\"; var E; (function (E) {})(E || (E = {}));",
        ),
        // One on a line of its own stays.
        (
            "enum E {\n\t// only\n}\n",
            "\"use strict\";\nvar E;\n(function (E) {\n    // only\n})(E || (E = {}));\n",
        ),
    ]);
}

/// TypeScript reads an exported array pattern by index and its rest by `slice`, where a
/// destructuring would iterate, so a `Set` or a generator gives each name what TypeScript gives.
#[test]
fn an_exported_array_pattern_reads_by_index_as_typescript_does() {
    assert_emits(&[
        (
            "namespace N { export const [a, , b] = o; }",
            "\"use strict\"; var N; (function (N) { N.a = o[0], N.b = o[2]; })(N || (N = {}));",
        ),
        (
            "namespace N { export const [a = 1, [b] = [], { d }] = o; }",
            "\"use strict\"; var N; (function (N) { var _a, _b, _c; _a = o[0], N.a = _a === void 0 \
                ? 1 : _a, _b = o[1], _c = _b === void 0 ? [] : _b, N.b = _c[0], N.d = o[2].d; })(N \
                || (N = {}));",
        ),
        (
            "namespace N { export const [a, ...r] = f(); }",
            "\"use strict\"; var N; (function (N) { var _a; _a = f(), N.a = _a[0], N.r = \
                _a.slice(1); })(N || (N = {}));",
        ),
        (
            "namespace N { const _a = 1; export const { k: [m, ...n] = [], z = g() } = o; }",
            "\"use strict\"; var N; (function (N) { var _b, _c, _d; const _a = 1; _b = o.k, _c = \
                _b === void 0 ? [] : _b, N.m = _c[0], N.n = _c.slice(1), _d = o.z, N.z = _d === \
                void 0 ? g() : _d; })(N || (N = {}));",
        ),
        // An object's rest leaves out each key before it, so it reads in one destructuring
        // where TypeScript calls its `__rest` helper last.
        (
            "namespace N { export const { k: [m, ...n], ...x } = o; }",
            "\"use strict\"; var N; (function (N) { var _a, _b; ({ k: _a, ..._b } = o), N.m = \
                _a[0], N.n = _a.slice(1), N.x = _b; })(N || (N = {}));",
        ),
        (
            "namespace N { export const [] = o, {} = f(); }",
            "\"use strict\"; var N; (function (N) { var _a, _b; _a = o, _b = f(); })(N || (N = \
                {}));",
        ),
    ]);
}

/// TypeScript assigns each exported name as it reads it, so a default after a name, or a function
/// that runs later, reads what the namespace holds then.
#[test]
fn an_exported_pattern_reads_a_name_through_the_namespace_as_it_is_assigned() {
    assert_emits(&[
        (
            "namespace N { export const [a, b = a] = [1]; }",
            "\"use strict\"; var N; (function (N) { var _a, _b; _a = [1], N.a = _a[0], _b = _a[1], \
                N.b = _b === void 0 ? N.a : _b; })(N || (N = {}));",
        ),
        (
            "namespace N { export const a = 1, [b = a] = o; }",
            "\"use strict\"; var N; (function (N) { var _a; N.a = 1, _a = o[0], N.b = _a === void \
                0 ? N.a : _a; })(N || (N = {}));",
        ),
        (
            "namespace N { export const { x = y, y } = o; }",
            "\"use strict\"; var N; (function (N) { var _a; _a = o.x, N.x = _a === void 0 ? N.y : \
                _a, N.y = o.y; })(N || (N = {}));",
        ),
        (
            "namespace N { export let [a, b = () => a] = [1]; a = 5; }",
            "\"use strict\"; var N; (function (N) { var _a, _b; _a = [1], N.a = _a[0], _b = _a[1], \
                N.b = _b === void 0 ? () => N.a : _b; N.a = 5; })(N || (N = {}));",
        ),
        (
            "namespace N { export const [a] = [1], f = () => a; }",
            "\"use strict\"; var N; (function (N) { N.a = [1][0], N.f = () => N.a; })(N || (N = \
                {}));",
        ),
    ]);
}

/// TypeScript writes an alias in a block of a namespace as it writes one in the namespace's body:
/// a `var`, also where it is a statement's body.
#[test]
fn an_alias_in_a_block_of_a_namespace_is_written_as_one_in_its_body() {
    for (typescript, javascript) in [
        (
            "namespace N { { import X = A.B; console.log(X); } }",
            "\"use strict\"; var N; \
                (function (N) { { var X = A.B; console.log(X); } })(N || (N = {}));",
        ),
        (
            "namespace N { if (A) import X = A.B; }",
            "\"use strict\"; var N; (function (N) { if (A) var X = A.B; })(N || (N = {}));",
        ),
        (
            "namespace N { while (0) import X = A.B; }",
            "\"use strict\"; var N; (function (N) { while (0) var X = A.B; })(N || (N = {}));",
        ),
        (
            "namespace N { l: import X = A.B; }",
            "\"use strict\"; var N; (function (N) { l: var X = A.B; })(N || (N = {}));",
        ),
        (
            "namespace N { if (A) { import X = A; console.log(X); } }",
            "\"use strict\"; var N; \
                (function (N) { if (A) { var X = A; console.log(X); } })(N || (N = {}));",
        ),
        (
            "namespace N { function f() { { import X = A.B; return X; } } }",
            "\"use strict\"; var N; \
                (function (N) { function f() { { var X = A.B; return X; } } })(N || (N = \
                {}));",
        ),
    ] {
        assert_eq!(
            emitted_below_the_top_level(typescript),
            printed(javascript),
            "{typescript}"
        );
    }
}

/// An alias of a module stays as TypeScript keeps it below a namespace's body.
#[test]
fn an_alias_of_a_module_below_a_namespaces_body_stays() {
    for typescript in [
        "namespace N { { import X = require('y'); } }",
        "namespace N { function f() { import X = require('y'); } }",
    ] {
        let emitted = emitted_below_the_top_level(typescript);
        assert!(emitted.contains("import X = require(\"y\");"), "{emitted}");
    }
}

/// TypeScript's parser reads `global {}` without `declare`, and its emit lowers one with values as
/// a namespace named `global`; only its checker refuses it.
#[test]
fn a_global_block_without_declare_lowers_as_a_namespace() {
    assert_emits(&[
        (
            "global { export const a = 1; }",
            "\"use strict\"; var global; (function (global) { global.a = 1; })(global || (global = \
                {}));",
        ),
        (
            "function f() { global { const a = 1; } }",
            "\"use strict\"; function f() { let global; (function (global) { const a = 1; \
                })(global || (global = {})); }",
        ),
        ("global { interface X {} }", "\"use strict\";"),
    ]);
}
