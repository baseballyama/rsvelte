//! A `static` method named `constructor` in a `.svelte.ts` module, which TypeScript's parser
//! reads as the constructor.

use super::*;

#[test]
fn a_typescript_module_reads_a_static_method_named_constructor_as_its_emit_does() {
    // TypeScript 6.0.3's emit, then svelte 5.63.0's `compileModule`.
    let constructor =
        "import * as $ from \"svelte/internal/client\";\nexport class C {\n\tconstructor() {}\n}\n";
    for source in [
        "export class C { @d static constructor() {} }",
        "export class C { private static constructor() {} }",
        "export class C { @d static \"constructor\"() {} }",
        "export class C { static constructor() { type T = 1; } }",
        "export class C { static constructor() { interface I {} } }",
    ] {
        assert_eq!(
            compile("a.svelte.ts", source, Target::Client),
            constructor,
            "{source}"
        );
    }
    // A `static` field with a value makes a class declaration TypeScript's emit transforms.
    assert!(
        compile(
            "a.svelte.ts",
            "export class C { static constructor() {} static s = 1; }",
            Target::Client
        )
        .contains("\tconstructor() {}\n\tstatic s = 1;")
    );
    // A class without TypeScript keeps the method.
    assert!(
        compile(
            "a.svelte.ts",
            "export class C { static constructor() {} }",
            Target::Client
        )
        .contains("static constructor()")
    );
}
