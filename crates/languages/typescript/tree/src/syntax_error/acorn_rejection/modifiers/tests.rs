use oxc_span::SourceType;
use rsvelte_kernel::source::positions::Span;

use crate::{Tree, TypeScriptReader};

/// Whether a host whose parser is acorn, after `reader` reads it, rejects `text`, a TypeScript
/// program.
fn rejects(reader: TypeScriptReader, text: &str) -> bool {
    Tree::build(text, |builder| {
        builder.read_as_acorn(reader);
        let range = Span::new(0, text.len() as u32);
        builder.program(range, SourceType::ts()).map_err(Into::into)
    })
    .is_err()
}

#[test]
fn acorn_typescript_reads_the_modifiers_in_the_orders_it_allows() {
    // Svelte 5.62.0 compiles each in a component.
    for member in [
        "abstract protected m(): void;",
        "abstract public m(): void;",
        "abstract protected get x(): number;",
        "abstract protected x: number;",
        "abstract private m(): void;",
        "abstract async m(): void;",
        "protected abstract m(): void;",
        "declare accessor x: number;",
        "declare accessor readonly x = 1;",
        "accessor declare readonly x = 1;",
        // acorn-typescript reads `accessor` before a method, and a private field's initializer.
        "accessor m() {}",
        "accessor static m() {}",
        "declare #x = 1;",
        // acorn-typescript reads the modifiers of any class method's parameter.
        "m(public x) {}",
        "set s(private readonly v) {}",
    ] {
        let text = format!("abstract class C {{ {member} }}");
        assert!(
            !rejects(TypeScriptReader::AcornTypescript, &text),
            "{text:?}"
        );
    }
}

#[test]
fn acorn_typescript_rejects_the_modifiers_in_the_orders_it_does_not_allow() {
    // Svelte 5.62.0 rejects each in a component.
    for member in [
        "static public m() {}",
        "readonly private x = 1;",
        "override public m() {}",
        "async public m() {}",
        "static abstract m(): void;",
        "accessor async x = 1;",
        // acorn-typescript refuses the initializer of an ambient field.
        "declare accessor x = 1;",
        "accessor declare x = 1;",
        "public declare accessor x = 1;",
        "static declare accessor x = 1;",
        "declare accessor readonly x: number = 1;",
        "m(static x) {}",
        "m(readonly public x) {}",
    ] {
        let text = format!("abstract class C extends B {{ {member} }}");
        assert!(
            rejects(TypeScriptReader::AcornTypescript, &text),
            "{text:?}"
        );
    }
}

#[test]
fn an_erasure_removes_the_typescript_modifiers_before_acorn_reads_the_rest() {
    // TypeScript 6.0.3's emit, then svelte 5.62.0's `compileModule`, compiles each.
    for member in [
        "static public m() {}",
        "readonly private x = 1;",
        "override public m() {}",
        "async public m() {}",
        "async private *m() {}",
        "public public m() {}",
        "readonly m() {}",
        "constructor(readonly public x: number) { super(); }",
        // TypeScript's emit drops every modifier of a parameter and `declare` from a method.
        "constructor(public static x: number) { super(); }",
        "m(declare x) {}",
        "declare m() {}",
    ] {
        let text = format!("class C extends B {{ {member} }}");
        assert!(!rejects(TypeScriptReader::Erasing, &text), "{text:?}");
    }
}

#[test]
fn an_erasure_leaves_javascript_s_modifiers_for_acorn_to_reject() {
    // svelte 5.62.0's `compileModule` of TypeScript 6.0.3's emit rejects each.
    for member in [
        "async static m() {}",
        "async async m() {}",
        "async public static m() {}",
        "public async x = 1;",
    ] {
        let text = format!("class C extends B {{ {member} }}");
        assert!(rejects(TypeScriptReader::Erasing, &text), "{text:?}");
    }
}

#[test]
fn a_part_with_many_modifier_errors_is_walked_once() {
    // Walking the part for each error took minutes at this size.
    let members = (0..20_000).map(|i| format!("static public m{i}() {{}}"));
    let text = format!("class C {{ {} }}", members.collect::<String>());
    assert!(!rejects(TypeScriptReader::Erasing, &text));
}

#[test]
fn acorn_reads_no_modifier_on_a_function_s_parameter() {
    // Svelte 5.63.0 rejects each in a component.
    for text in ["function f(public x) {}", "const f = (public x) => 1;"] {
        assert!(rejects(TypeScriptReader::AcornTypescript, text), "{text:?}");
    }
}

#[test]
fn an_erasure_keeps_an_abstract_method_s_body() {
    // TypeScript 6.0.3's emit keeps the method without `abstract`.
    let text = "abstract class C { abstract m() {} }";
    assert!(!rejects(TypeScriptReader::Erasing, text));
}

#[test]
fn acorn_typescript_reads_the_modifiers_of_an_object_method_s_parameter() {
    // Svelte 5.63.0 compiles each in a component.
    for text in [
        "const o = { m(public x) {} };",
        "const o = { set s(public v) {} };",
    ] {
        assert!(
            !rejects(TypeScriptReader::AcornTypescript, text),
            "{text:?}"
        );
    }
}

#[test]
fn an_erasure_leaves_javascript_s_words_on_a_parameter_that_is_no_property() {
    // TypeScript 6.0.3's emit keeps `static`, which svelte 5.63.0's `compileModule` rejects.
    for member in ["m(static x) {}", "constructor(static x) {}"] {
        let text = format!("class C {{ {member} }}");
        assert!(rejects(TypeScriptReader::Erasing, &text), "{text:?}");
    }
}

#[test]
fn acorn_reads_no_modifier_on_a_function_s_parameter_inside_a_method_s_parameters() {
    // Svelte 5.63.0 rejects each in a component.
    for text in [
        "class C { m(x = (public y) => 1) {} }",
        "class C { m(x = function (public y) {}) {} }",
        "class C { constructor(x = (readonly y) => 1) {} }",
        "class C { m(x: (public y: number) => void) {} }",
        "const o = { m(x = (public y) => y) {} };",
    ] {
        assert!(rejects(TypeScriptReader::AcornTypescript, text), "{text:?}");
    }
}

#[test]
fn a_method_s_parameter_after_a_function_in_its_parameters_keeps_its_modifiers() {
    // Svelte 5.63.0 compiles each in a component.
    for text in [
        "class C { m(a = (y) => 1, public z) {} }",
        "class C { m(a = function (y) {}, readonly z) {} }",
        "class C { constructor(a = (y) => 1, public z) {} }",
    ] {
        assert!(
            !rejects(TypeScriptReader::AcornTypescript, text),
            "{text:?}"
        );
    }
}

#[test]
fn an_erasure_drops_every_modifier_of_a_parameter_with_typescript_s() {
    // TypeScript 6.0.3's emit writes each parameter as its bare name.
    for text in [
        "class C { m(public static x) {} }",
        "function f(public static x) {}",
        "const f = (public static x) => x;",
        "const o = { m(public async x) {} };",
    ] {
        assert!(!rejects(TypeScriptReader::Erasing, text), "{text:?}");
    }
}

#[test]
fn an_erasure_reads_the_modifiers_typescript_s_emit_drops_from_an_object_literal() {
    // TypeScript 6.0.3's emit drops each modifier, and svelte 5.63.0's `compileModule` compiles it.
    for text in [
        "const o = { public x: 1 };",
        "const o = { static x: 1 };",
        "const o = { readonly [k]: 1 };",
        "const o = { public m() {} };",
        "const o = { public async m() {} };",
        "class C { declare get m() { return 1; } }",
    ] {
        assert!(!rejects(TypeScriptReader::Erasing, text), "{text:?}");
    }
    // The emit keeps `static` and `accessor` on a method, which acorn rejects. TypeScript reads
    // `default` before a property as a name, so rsvelte refuses these rather than erase it.
    for text in [
        "const o = { static m() {} };",
        "const o = { accessor m() {} };",
        "const o = { default x: 1 };",
        "const o = { default [k]: 1 };",
        "const o = { default public x: 1 };",
        "const o = { default \"s\": 1 };",
        "const o = { default 0: 1 };",
        "const o = { default y };",
        "const o = { export default x: 1 };",
        "class C { f = { default x: 1 }; }",
    ] {
        assert!(rejects(TypeScriptReader::Erasing, text), "{text:?}");
    }
}
