//! A TypeScript declaration as the body of an `if`, a loop or a label, which acorn-typescript
//! reads as any statement.

use rsvelte_svelte_compile::Target;

use super::{compile, squashed};

#[test]
fn a_declaration_as_a_statements_body_is_erased_as_upstream_does() {
    // From svelte 5.63.0, which writes an empty statement where the declaration was.
    for (script, body) in [
        ("if (1) type K = 1;", "if(1);"),
        ("if (1) type K<T> = T;", "if(1);"),
        ("if (1) interface I extends J {}", "if(1);"),
        ("if (1) declare let x;", "if(1);"),
        ("if (1) declare const x: number;", "if(1);"),
        ("if (1) declare class A {}", "if(1);"),
        ("while (0) type K = 1;", "while(0);"),
        ("for (;;) type K = 1;", "for(;;);"),
        ("for (const x of y) interface I {}", "for(constxofy);"),
        ("l: type K = 1;", "l:;"),
        ("if (1) ; else type K = 1;", "if(1);else;"),
        ("do type K = 1; while (0)", "do;while(0);"),
    ] {
        let source = format!("<script lang=\"ts\">{script}</script>");
        for target in [Target::Client, Target::Server] {
            let output = squashed(&source, target);
            assert!(output.contains(body), "{script} on {target:?}: {output}");
        }
    }
    // acorn-typescript keeps an abstract class there, as JavaScript.
    let output = squashed(
        "<script lang=\"ts\">if (1) abstract class A {}</script>",
        Target::Client,
    );
    assert!(output.contains("if(1)classA{}"), "{output}");
}

#[test]
fn a_declaration_upstream_refuses_as_a_statements_body_stays_refused() {
    // svelte 5.63.0 reads `type as` and `type satisfies` as an expression it cannot finish, and
    // refuses an enum as a TypeScript feature.
    for (script, code) in [
        ("if (1) type as = 1;", "js_parse_error"),
        ("if (1) type satisfies = 1;", "js_parse_error"),
        ("if (1) enum E {}", "typescript_invalid_feature"),
    ] {
        let source = format!("<script lang=\"ts\">{script}</script>");
        assert_eq!(
            compile(&source, Target::Client),
            Err(code.to_owned()),
            "{script}"
        );
    }
}
