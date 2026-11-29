//! A re-export in a namespace of a `.svelte.ts` module: an error only TypeScript's checker reports,
//! so its emit, which upstream reads, drops it.

use super::*;

#[test]
fn a_typescript_module_drops_a_namespace_re_export() {
    // TypeScript 6.0.3's emit, then svelte 5.59.1's `compileModule`, on both targets; the emitted
    // namespaces are in the lowering's form.
    let erased = "exportconstx=1;";
    let empty = "letN;(function(_N){})(N||(N={}));exportconstx=1;";
    let value = "letN;(function(_N){constv=1;})(N||(N={}));exportconstx=1;";
    for (source, want) in [
        ("namespace N { type T = 1; export { T }; }", erased),
        ("namespace N { interface I {} export { I }; }", erased),
        ("namespace N { type T = 1; export type { T }; }", erased),
        ("namespace N { type T = 1; export { T as U }; }", erased),
        ("type T = 1;\nnamespace N { export { T }; }", erased),
        (
            "namespace N { namespace M { type T = 1; export { T }; } }",
            erased,
        ),
        ("namespace N { const v = 1; export { v }; }", value),
        ("namespace N { const v = 1; export { v as w }; }", value),
        ("namespace N { export { Math }; }", empty),
        (
            "namespace N { declare const v: number; export { v }; }",
            empty,
        ),
    ] {
        let source = format!("{source}\nexport const x = 1;\n");
        for target in [Target::Client, Target::Server] {
            assert_eq!(body(&source, target), want, "{source:?}");
        }
    }
}
