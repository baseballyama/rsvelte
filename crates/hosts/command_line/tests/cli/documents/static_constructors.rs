//! A `static` or `async` method named `constructor`, which TypeScript's parser reads as the
//! constructor.

use super::task;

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
