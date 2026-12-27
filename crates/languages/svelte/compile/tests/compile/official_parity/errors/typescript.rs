//! TypeScript that upstream's own stripping refuses as a feature.

use rsvelte_svelte_compile::Target;

use super::{compile, compile_at};

#[test]
fn a_typescript_feature_is_refused_before_the_template_is_analyzed() {
    assert_eq!(
        compile_at(
            "<script lang=\"ts\">enum E { A }</script>\n<svelte:window bind:foo={x} />",
            Target::Client
        )
        .err(),
        Some(("typescript_invalid_feature".to_owned(), (18, 30)))
    );
}

#[test]
fn an_accessor_field_is_refused_in_a_component_even_when_ambient() {
    // Svelte 5.63.0 refuses each as a TypeScript feature; acorn-typescript reads an ambient
    // field's initializer when the field is `readonly` without a type.
    for member in [
        "declare accessor x: number;",
        "accessor declare x: number;",
        "declare accessor readonly x = 1;",
        "accessor readonly declare x = 1;",
    ] {
        for script in ["<script lang=\"ts\">", "<script module lang=\"ts\">"] {
            let source = format!("{script}abstract class C {{ {member} }}</script>");
            assert_eq!(
                compile(&source, Target::Client),
                Err("typescript_invalid_feature".to_owned()),
                "{source}"
            );
        }
    }
}

#[test]
fn a_component_compiles_the_modifiers_acorn_typescript_reads() {
    // Svelte 5.63.0 compiles each: acorn-typescript reads these modifiers, and upstream's stripping
    // drops a `declare class` it does not export.
    for script in [
        "class C { accessor m() {} }",
        "class C { declare #x = 1; }",
        "class C { m(public x) {} }",
        "class C { set s(public v) {} }",
        "declare class C { accessor x: number; }",
        "declare abstract class C { abstract accessor x: number; }",
    ] {
        let source = format!("<script lang=\"ts\">{script}</script>");
        assert_eq!(compile(&source, Target::Client).err(), None, "{source}");
    }
}

#[test]
fn a_decorator_on_a_method_without_a_body_is_a_typescript_feature() {
    // Svelte 5.63.0 refuses each as a TypeScript feature: acorn-typescript reads the decorator,
    // which upstream's stripping then refuses.
    for script in [
        "<script lang=\"ts\">class C { @d m(): void; m() {} }</script>",
        "<script module lang=\"ts\">class C { @d m(): void; m() {} }</script>",
        "<script lang=\"ts\">abstract class C { @d abstract m(): void; }</script>",
    ] {
        assert_eq!(
            compile(script, Target::Client),
            Err("typescript_invalid_feature".to_owned()),
            "{script}"
        );
    }
}

#[test]
fn a_component_keeps_a_static_method_named_constructor() {
    // Svelte 5.63.0 compiles each, and its stripping keeps the method a static one.
    for script in [
        "class C { private static constructor() {} }",
        "class C { static constructor(public x) {} }",
    ] {
        let source = format!("<script lang=\"ts\">{script}</script>");
        let output =
            compile(&source, Target::Client).unwrap_or_else(|code| panic!("{source}: {code}"));
        assert!(output.contains("static constructor("), "{source}: {output}");
    }
}
