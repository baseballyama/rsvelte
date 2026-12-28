//! A namespace or an import alias below the top level of a `.svelte.ts` module: an error only
//! TypeScript's checker reports, so its emit keeps one with values where it stands.

use super::*;

#[test]
fn a_typescript_module_lowers_a_namespace_below_the_top_level() {
    // TypeScript 6.0.3's emit, then svelte 5.63.0's `compileModule`, on both targets.
    let object = "(function(N){N.a=1;})(N||(N={}));";
    for (source, want) in [
        (
            "{ namespace N { export const a = 1; } }",
            format!("{{letN;{object}}}export{{}};"),
        ),
        (
            "if (1) namespace N { export const a = 1; }",
            format!("if(1){{varN;{object}}}export{{}};"),
        ),
        (
            "label: namespace N { export const a = 1; }",
            format!("label:{{varN;{object}}}export{{}};"),
        ),
        (
            "while (0) namespace N { export const a = 1; }",
            format!("while(0){{varN;{object}}}export{{}};"),
        ),
        (
            "namespace M { { namespace N { export const a = 1; } } }",
            format!("varM;(function(M){{{{letN;{object}}}}})(M||(M={{}}));export{{}};"),
        ),
        (
            "{ namespace N { export type T = 1; } }",
            "{}export{};".to_owned(),
        ),
        (
            "declare const Y: any;\n{ import X = Y.Z; console.log(X); }",
            "{varX=Y.Z;console.log(X);}export{};".to_owned(),
        ),
        (
            "declare const Y: any;\n{ import type X = Y.Z; }",
            "{}export{};".to_owned(),
        ),
        ("if (1) namespace E {}", "if(1);export{};".to_owned()),
        (
            "namespace Q { export const z = 1; }\nif (1) import X = Q.z;\nconsole.log(X);",
            "varQ;(function(Q){Q.z=1;})(Q||(Q={}));if(1)varX=Q.z;console.log(X);export{};"
                .to_owned(),
        ),
        (
            "namespace Q { export const z = 1; }\nwhile (0) import X = Q.z;",
            "varQ;(function(Q){Q.z=1;})(Q||(Q={}));while(0)varX=Q.z;export{};".to_owned(),
        ),
    ] {
        let source = format!("{source}\nexport {{}};\n");
        for target in [Target::Client, Target::Server] {
            assert_eq!(body(&source, target), want, "{source:?}");
        }
    }
    let source = "function f() { namespace N { export const a = 1; } return N; }\nexport { f };";
    let want = format!("functionf(){{letN;{object}returnN;}}export{{f}};");
    assert_eq!(body(source, Target::Client), want);
}

#[test]
fn a_typescript_module_refuses_a_module_import_or_export_below_the_top_level() {
    // TypeScript 6.0.3's emit keeps each, which svelte 5.63.0's `compileModule` refuses.
    for source in [
        "declare const Y: any;\n{ export import X = Y.Z; }",
        "{ import a from 'b'; }",
        "{ export const a = 1; }",
    ] {
        let output = output("a.svelte.ts", source, Target::Client);
        assert!(!output.diagnostics.is_empty(), "{source:?}");
    }
}
