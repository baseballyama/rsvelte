//! A class method's `declare` or `readonly`: acorn-typescript rejects one only where a `(`
//! follows the method's name, so not before its type parameters.

use rsvelte_svelte_compile::CompileOptions;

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

/// Members of a subclass, compiled by svelte 5.63.0, where acorn-typescript reads `declare` or
/// `readonly` as a modifier: before `async`, `*`, `get` or `set`.
const ACCEPTED: &[&str] = &[
    "static declare m<T>() {}",
    "public declare m<T>() {}",
    "declare public m<T>() {}",
    "declare static m<T>() {}",
    "declare async m<T>() {}",
    "declare *m<T>() {}",
    "readonly get m<T>() { return 1; }",
    "override readonly m<T>() {}",
    "static declare m<T>() {}",
    "static readonly get m<T>() { return 1; }",
];

/// Members svelte 5.63.0 rejects: after `async` the word is the method's name, `declare` is not
/// allowed on a getter, and a setter needs exactly one parameter.
const REJECTED: &[&str] = &[
    "async declare m<T>() {}",
    "async declare m<T>(): void;",
    "async readonly m<T>() {}",
    "async readonly m<T>(): void;",
    "static async declare m<T>() {}",
    "public async readonly m<T>() {}",
    "declare get m<T>() { return 1; }",
    "readonly set m<T>() {}",
];

/// Members where a `static` ends its line, which acorn-typescript reads as a field named
/// `static` before the method: svelte 5.63.0 compiles `static\ndeclare m<T>() {}` to
/// `static; m() {}`. oxc reads the `static` as a modifier, so rsvelte refuses them rather than
/// compile another class.
const STATIC_FIELDS: &[&str] = &[
    "static\ndeclare m<T>() {}",
    "static\r\ndeclare m<T>() {}",
    "static\nreadonly m<T>() {}",
    "static\r\nreadonly m<T>() {}",
    "declare static\nm<T>() {}",
    "static\nreadonly get m<T>() { return 1; }",
    "readonly static\nget m<T>() { return 1; }",
];

#[test]
fn a_method_s_declare_or_readonly_is_a_modifier_only_where_acorn_typescript_reads_one() {
    let outcome = |member: &str, error: bool| {
        let source =
            format!("<script lang=\"ts\">class P {{}}\nclass C extends P {{ {member} }}</script>");
        (source, error.then_some(("js_parse_error", "", 0)))
    };
    let cases: Vec<_> = (ACCEPTED.iter().map(|member| outcome(member, false)))
        .chain(REJECTED.iter().map(|member| outcome(member, true)))
        .collect();
    let cases: Vec<_> = cases
        .iter()
        .map(|(source, expected)| (source.as_str(), *expected))
        .collect();
    assert_component_outcomes(&cases);
}

#[test]
fn a_static_that_ends_its_line_is_refused_rather_than_read_as_a_modifier() {
    for member in STATIC_FIELDS {
        let source =
            format!("<script lang=\"ts\">class P {{}}\nclass C extends P {{ {member} }}</script>");
        let outcome = rsvelte_svelte_compile::compile(&source, &CompileOptions::default());
        let code = outcome.err().map(|error| error.code.to_string());
        assert_eq!(code.as_deref(), Some("js_parse_error"), "{source}");
    }
}
