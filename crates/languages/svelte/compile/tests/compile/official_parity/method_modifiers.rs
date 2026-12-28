//! A class method's `declare` or `readonly`: acorn-typescript rejects one only where a `(`
//! follows the method's name, so not before its type parameters.

use super::outcomes::{Outcome, assert_component_outcomes};

const DECLARE: &str = "Class methods cannot have the 'declare' modifier.";
const READONLY: &str = "Class methods cannot have the 'readonly' modifier.";

/// Each component and what svelte 5.63.0 gives for it in runes mode.
const CASES: &[(&str, Outcome<'_>)] = &[
    (
        "<script lang=\"ts\">class C { declare m<T>(x: T): T { return x; } }</script>",
        None,
    ),
    (
        "<script lang=\"ts\">class C { declare static m<T>(x: T) { return x; } }</script>",
        None,
    ),
    (
        "<script lang=\"ts\">class C { declare m?<T>(x: T) { return x; } }</script>",
        None,
    ),
    (
        "<script lang=\"ts\">class C { readonly m<T>(x: T) { return x; } }</script>",
        None,
    ),
    (
        "<script lang=\"ts\">class C { m() { class D { declare n<T>() {} } } }</script>",
        None,
    ),
    (
        "<script lang=\"ts\">class C { declare m(x) { return x; } }</script>",
        Some(("js_parse_error", DECLARE, 28)),
    ),
    (
        "<script lang=\"ts\">class C { readonly m(x) { return x; } }</script>",
        Some(("js_parse_error", READONLY, 28)),
    ),
    (
        "<script lang=\"ts\">class C { m<U>() { class D { declare n() {} } } }</script>",
        Some(("js_parse_error", DECLARE, 47)),
    ),
    (
        "<script lang=\"ts\">class C { export m<T>(x: T) { return x; } }</script>",
        Some(("js_parse_error", "Unexpected token", 28)),
    ),
];

#[test]
fn a_method_s_declare_or_readonly_before_type_parameters_compiles() {
    assert_component_outcomes(CASES);
}
