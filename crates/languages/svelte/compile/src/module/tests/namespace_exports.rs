//! A re-export in a namespace of a `.svelte.ts` module: an error only TypeScript's checker reports,
//! so its emit, which upstream reads, drops it.

use super::*;

#[test]
fn a_typescript_module_drops_a_namespace_re_export() {
    // TypeScript 6.0.3's emit, then svelte 5.59.1's `compileModule`, on both targets.
    let erased = "exportconstx=1;";
    let empty = "varN;(function(N){})(N||(N={}));exportconstx=1;";
    let value = "varN;(function(N){constv=1;})(N||(N={}));exportconstx=1;";
    let outer = "constv=1;varN;(function(N){})(N||(N={}));exportconstx=1;";
    for (source, want) in [
        ("namespace N { type T = 1; export { T }; }", erased),
        ("namespace N { interface I {} export { I }; }", erased),
        ("namespace N { type T = 1; export type { T }; }", erased),
        ("namespace N { type T = 1; export { T as U }; }", erased),
        ("type T = 1;\nnamespace N { export { T }; }", erased),
        ("interface T {}\nnamespace N { export { T }; }", erased),
        ("namespace N { export { T }; type T = 1; }", erased),
        (
            "namespace M { export type Q = 1; }\nnamespace N { export { M }; }",
            erased,
        ),
        ("namespace N { export {}; }", erased),
        (
            "namespace N { namespace M { type T = 1; export { T }; } }",
            erased,
        ),
        ("namespace N { const v = 1; export { v }; }", value),
        ("namespace N { const v = 1; export { v as w }; }", value),
        ("namespace N { export { Math }; }", empty),
        (
            "import type { T } from 'x';\nnamespace N { export { T }; }",
            empty,
        ),
        ("namespace N { export { T } from 'x'; }", empty),
        ("namespace N { export * from 'x'; }", empty),
        ("const v = 1;\nnamespace N { export { v }; }", outer),
        // TypeScript's binder does not read `type` on an export list.
        ("const v = 1;\nnamespace N { export type { v }; }", outer),
        (
            "namespace N { type T = 1; const T = 2; export { T }; }",
            "varN;(function(N){constT=2;})(N||(N={}));exportconstx=1;",
        ),
        (
            "namespace N { declare const v: number; export { v }; }",
            empty,
        ),
        (
            "namespace A { export { B }; const v = 1; }\nnamespace B { export { A }; }",
            concat!(
                "varA;(function(A){constv=1;})(A||(A={}));",
                "varB;(function(B){})(B||(B={}));exportconstx=1;"
            ),
        ),
        (
            "namespace B { export { A }; }\nnamespace A { export { B }; const v = 1; }",
            concat!(
                "varB;(function(B){})(B||(B={}));",
                "varA;(function(A){constv=1;})(A||(A={}));exportconstx=1;"
            ),
        ),
        (
            "export as namespace T;\ntype T = 1;\nnamespace N { export { T }; }",
            empty,
        ),
    ] {
        let source = format!("{source}\nexport const x = 1;\n");
        for target in [Target::Client, Target::Server] {
            assert_eq!(body(&source, target), want, "{source:?}");
        }
    }
}

#[test]
fn a_typescript_module_lowers_an_exported_import_and_a_dotted_namespace() {
    // TypeScript 6.0.3's emit, then svelte 5.62.0's `compileModule`.
    for (source, client) in [
        (
            "namespace N { export import A = require('x'); } export const y = N.A;",
            "varN;(function(N){})(N||(N={}));exportconsty=N.A;",
        ),
        // TypeScript reads an exported alias of a type as a member too.
        (
            "namespace N { export import type A = require('x'); console.log(A); } export {};",
            "varN;(function(N){console.log(N.A);})(N||(N={}));export{};",
        ),
        (
            concat!(
                "namespace N { export import type A = B.C; }",
                " namespace N { console.log(A); } export {};"
            ),
            concat!(
                "varN;(function(N){})(N||(N={}));",
                "(function(N){console.log(N.A);})(N||(N={}));export{};"
            ),
        ),
        (
            "export namespace N.M { export const a = 1; }",
            "exportvarN;(function(N){varM;(function(M){M.a=1;})(M=N.M||(N.M={}));})(N||(N={}));",
        ),
    ] {
        assert_eq!(body(source, Target::Client), client, "{source:?}");
    }
}

#[test]
fn a_rune_a_namespace_exports_is_misplaced_as_in_typescripts_emit() {
    // svelte 5.62.0 reads `N.count = $state(0)`, an assignment, in TypeScript 6.0.3's emit.
    for source in [
        "export namespace N { export let count = $state(0); }",
        "export namespace N { export const d = $derived(1); }",
        "export namespace N.M { export let count = $state(0); }",
        "export enum E { A = $state(0) }",
    ] {
        let output = output("a.svelte.ts", source, Target::Client);
        let codes: Vec<_> = output.diagnostics.iter().map(|d| &*d.code).collect();
        assert_eq!(codes, ["state_invalid_placement"], "{source:?}");
    }
    // A name it keeps is declared in the emit's function.
    let source =
        "export namespace N { let count = $state(0); export function get() { return count; } }";
    assert!(
        output("a.svelte.ts", source, Target::Client)
            .diagnostics
            .is_empty()
    );
}

#[test]
fn a_namespace_exports_its_default_class_under_the_class_s_name() {
    // TypeScript 6.0.3's emit, then svelte 5.63.0's `compileModule`, on both targets.
    for (source, want) in [
        (
            "namespace N { export default class C {} console.log(C); }",
            "varN;(function(N){classC{}N.C=C;console.log(C);})(N||(N={}));export{};",
        ),
        (
            "namespace N { export default abstract class C {} }",
            "varN;(function(N){classC{}N.C=C;})(N||(N={}));export{};",
        ),
        (
            "namespace N { export default class {} }",
            "varN;(function(N){classdefault_1{}N.default_1=default_1;})(N||(N={}));export{};",
        ),
        (
            "namespace N { const default_1 = 1; export default class {} }",
            concat!(
                "varN;(function(N){constdefault_1=1;classdefault_2{}",
                "N.default_2=default_2;})(N||(N={}));export{};"
            ),
        ),
        (
            "namespace A { export default class {} namespace B { export default class {} } }",
            concat!(
                "varA;(function(A){classdefault_1{}A.default_1=default_1;",
                "letB;(function(B){classdefault_2{}B.default_2=default_2;})(B||(B={}));",
                "})(A||(A={}));export{};"
            ),
        ),
    ] {
        let source = format!("{source}\nexport {{}};\n");
        for target in [Target::Client, Target::Server] {
            assert_eq!(body(&source, target), want, "{source:?}");
        }
    }
    // TypeScript keeps a default function or value, which svelte then refuses.
    for source in [
        "namespace N { export default function f() {} }",
        "namespace N { export default 1; }",
    ] {
        let output = output("a.svelte.ts", source, Target::Client);
        assert!(!output.diagnostics.is_empty(), "{source:?}");
    }
}

#[test]
fn a_namespace_numbers_its_own_default_classes_before_the_namespaces_in_it() {
    // TypeScript 6.0.3's emit, then svelte 5.63.0's `compileModule`, on both targets.
    for (source, want) in [
        (
            "namespace A { namespace B { export default class {} } export default class {} }",
            concat!(
                "varA;(function(A){letB;(function(B){classdefault_2{}B.default_2=default_2;})",
                "(B||(B={}));classdefault_1{}A.default_1=default_1;})(A||(A={}));export{};"
            ),
        ),
        (
            concat!(
                "namespace A { namespace B { export default class {} } ",
                "namespace C { export default class {} } export default class {} }"
            ),
            concat!(
                "varA;(function(A){letB;(function(B){classdefault_2{}B.default_2=default_2;})",
                "(B||(B={}));letC;(function(C){classdefault_3{}C.default_3=default_3;})",
                "(C||(C={}));classdefault_1{}A.default_1=default_1;})(A||(A={}));export{};"
            ),
        ),
        (
            concat!(
                "namespace A { namespace B { namespace C { export default class {} } ",
                "export default class {} } export default class {} }"
            ),
            concat!(
                "varA;(function(A){letB;(function(B){letC;(function(C){classdefault_3{}",
                "C.default_3=default_3;})(C||(C={}));classdefault_2{}B.default_2=default_2;})",
                "(B||(B={}));classdefault_1{}A.default_1=default_1;})(A||(A={}));export{};"
            ),
        ),
        (
            concat!(
                "namespace A { namespace B { export default class {} } export default class {} }\n",
                "namespace D { export default class {} }"
            ),
            concat!(
                "varA;(function(A){letB;(function(B){classdefault_2{}B.default_2=default_2;})",
                "(B||(B={}));classdefault_1{}A.default_1=default_1;})(A||(A={}));",
                "varD;(function(D){classdefault_3{}D.default_3=default_3;})(D||(D={}));export{};"
            ),
        ),
        (
            concat!(
                "namespace A { namespace B { export default class {} } }\n",
                "namespace D { export default class {} }"
            ),
            concat!(
                "varA;(function(A){letB;(function(B){classdefault_1{}B.default_1=default_1;})",
                "(B||(B={}));})(A||(A={}));",
                "varD;(function(D){classdefault_2{}D.default_2=default_2;})(D||(D={}));export{};"
            ),
        ),
    ] {
        let source = format!("{source}\nexport {{}};\n");
        for target in [Target::Client, Target::Server] {
            assert_eq!(body(&source, target), want, "{source:?}");
        }
    }
}

#[test]
fn a_namespace_assigns_a_variable_it_exports_twice_without_declaring_it() {
    // TypeScript 6.0.3's emit, then svelte 5.63.0's `compileModule`, on both targets: the
    // redeclaration is only an error of TypeScript's checker.
    for (source, want) in [
        (
            "namespace N { export const a = 1; export const a = 2; }",
            "varN;(function(N){N.a=1;N.a=2;})(N||(N={}));export{};",
        ),
        (
            "namespace N { export var a = 1; export let a = 2; }",
            "varN;(function(N){N.a=1;N.a=2;})(N||(N={}));export{};",
        ),
        (
            "namespace N { export let a = 1; let a = 2; console.log(a); }",
            "varN;(function(N){N.a=1;leta=2;console.log(N.a);})(N||(N={}));export{};",
        ),
        (
            "namespace N { export function a() {} export const a = 1; console.log(a); }",
            "varN;(function(N){functiona(){}N.a=a;N.a=1;console.log(N.a);})(N||(N={}));export{};",
        ),
        (
            "namespace N { export const [a] = [1]; export const [a] = [2]; }",
            "varN;(function(N){N.a=[1][0];N.a=[2][0];})(N||(N={}));export{};",
        ),
        (
            "namespace N { export const { a } = { \"a\": 1 }; let a = 2; console.log(a); }",
            "varN;(function(N){N.a=({\"a\":1}).a;leta=2;console.log(N.a);})(N||(N={}));export{};",
        ),
        (
            "namespace N { export const a = 1; export const { b: [a] } = { b: [2] }; }",
            "varN;(function(N){N.a=1;N.a=({b:[2]}).b[0];})(N||(N={}));export{};",
        ),
        (
            "namespace N { export const a = 1; class a {} }",
            "varN;(function(N){N.a=1;classa{}})(N||(N={}));export{};",
        ),
        // A namespace of only types declares no value, so nothing is declared twice.
        (
            "namespace N { export const a = 1; namespace a { type T = 1; } console.log(a); }",
            "varN;(function(N){N.a=1;console.log(N.a);})(N||(N={}));export{};",
        ),
        (
            "namespace N { namespace M { export const a = 1; export const a = 2; } }",
            "varN;(function(N){letM;(function(M){M.a=1;M.a=2;})(M||(M={}));})(N||(N={}));export{};",
        ),
    ] {
        let source = format!("{source}\nexport {{}};\n");
        for target in [Target::Client, Target::Server] {
            assert_eq!(body(&source, target), want, "{source:?}");
        }
    }
    // A redeclaration the emit keeps is still refused.
    for source in [
        "namespace N { let a = 1; let a = 2; }",
        "namespace N { export class K {} export class K {} }",
        "export const a = 1; export const a = 2;",
        // TypeScript binds `a` to the local declared first, which rsvelte does not model yet.
        "namespace N { const a = 1; export const a = 2; console.log(a); }",
        "namespace N { function a() {} export const a = 2; }",
        // Only a later variable or class was compared with TypeScript's emit: a function, an enum,
        // or a namespace with values binds the name anew.
        "namespace N { export const a = 2; console.log(a); function a() { return 1; } }",
        "namespace N { console.log(a); export const a = 2; function a() {} }",
        "namespace N { export const a = 1; export function a() {} }",
        "namespace N { export const a = 1; console.log(typeof a); enum a { X } }",
        "namespace N { export const a = 1; typeof a; namespace a { export const x = 1; } }",
    ] {
        let output = output("a.svelte.ts", source, Target::Client);
        assert!(!output.diagnostics.is_empty(), "{source:?}");
    }
}
