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
