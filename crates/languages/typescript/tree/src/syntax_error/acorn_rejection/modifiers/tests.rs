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
