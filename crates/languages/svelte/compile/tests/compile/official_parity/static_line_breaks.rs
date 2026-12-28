//! A `static` that ends its line in a component's TypeScript class: acorn-typescript reads it as
//! a field named `static`, with the modifiers before it, and the member on the next line without
//! them. Pinned to svelte 5.63.0's class, whitespace removed.

use rsvelte_svelte_compile::{CompileOptions, compile};

/// Each member of `class C extends P`, and the class body svelte prints for it.
const CASES: &[(&str, &str)] = &[
    ("static\nx = 1;", "static;x=1;"),
    ("static\r\nx = 1;", "static;x=1;"),
    ("static\nm() {}", "static;m(){}"),
    ("public static\nx = 1;", "static;x=1;"),
    ("private static\nreadonly x = 1;", "static;x=1;"),
    ("static // c\nx = 1;", "static;//cx=1;"),
    ("static\nasync *m() {}", "static;async*m(){}"),
    ("static\ndeclare m<T>() {}", "static;m(){}"),
    ("static\r\ndeclare m<T>() {}", "static;m(){}"),
    ("static\nreadonly m<T>() {}", "static;m(){}"),
    (
        "static\nreadonly get m<T>() { return 1; }",
        "static;getm(){return1;}",
    ),
    // No member follows the line break, or `static` opens a block.
    ("static\n= 1;", "static=1;"),
    ("static\n{ f(); }", "static{f();}"),
    ("static x = 1;", "staticx=1;"),
];

#[test]
fn a_static_that_ends_its_line_is_a_field() {
    for (member, body) in CASES {
        let source = format!(
            "<script lang=\"ts\">const f = () => {{}};\nclass P {{ m() {{}} }}\nclass C extends P {{ {member} }}\nnew C();</script>"
        );
        let compiled = compile(&source, &CompileOptions::default())
            .unwrap_or_else(|error| panic!("{source}: {error:?}"));
        let code: String = compiled
            .js
            .code
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let expected = format!("classCextendsP{{{body}}}newC();");
        assert!(code.contains(&expected), "{member:?}: {}", compiled.js.code);
    }
}
