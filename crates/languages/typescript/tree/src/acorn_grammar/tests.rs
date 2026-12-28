use oxc_span::SourceType;
use rsvelte_kernel::source::positions::Span;

use crate::{Tree, TypeScriptReader};

/// Where acorn stops in `text`, a module read as acorn reads it: at a syntax error the part
/// reports, or where the tree shows syntax acorn rejects.
fn acorn_stops_at(text: &str, source_type: SourceType) -> Option<(String, u32)> {
    static CHECKED: &[&str] = &[];
    acorn_stops_leaving(text, source_type, &CHECKED)
}

/// Where acorn stops in `text` when the rules with the codes in `unchecked` are left to it.
fn acorn_stops_leaving(
    text: &str,
    source_type: SourceType,
    unchecked: &'static &'static [&'static str],
) -> Option<(String, u32)> {
    let mut failed = None;
    let built = Tree::build(text, |builder| {
        builder.read_as_acorn(TypeScriptReader::AcornTypescript);
        builder.leave_unchecked(unchecked);
        let range = Span::new(0, text.len() as u32);
        builder
            .program(range, source_type)
            .map(drop)
            .map_err(|error| {
                let diagnostic = &error.diagnostic;
                failed = Some((diagnostic.message.clone(), diagnostic.span.start_offset));
                error.into()
            })
    });
    let Ok((tree, ())) = built else {
        return failed;
    };
    (tree.acorn_rejection()).map(|error| {
        let diagnostic = error.diagnostic;
        (diagnostic.message, diagnostic.span.start_offset)
    })
}

#[test]
fn a_function_declared_as_a_statement_body_stops_acorn_in_module_code() {
    for (text, at) in [
        ("if (true) function g() {}", 10),
        ("if (true) {} else function g() {}", 18),
        ("lbl: function g() {}", 5),
        ("a: b: function g() {}", 6),
        ("while (0) function g() {}", 10),
        ("do function g() {} while (0)", 3),
        ("for (;;) function g() {}", 9),
        ("for (x of y) function g() {}", 13),
        ("function f() { if (true) function g() {} }", 25),
        // oxc's parser rejects these itself, at the same place.
        ("if (true) async function g() {}", 10),
        ("if (true) function* g() {}", 10),
    ] {
        for source_type in [SourceType::mjs(), SourceType::ts()] {
            assert_eq!(
                acorn_stops_at(text, source_type),
                Some(("Unexpected token".to_owned(), at)),
                "{text:?}"
            );
        }
    }
}

#[test]
fn a_declared_function_as_a_body_is_read() {
    for text in [
        "if (1) declare function f();",
        "if (1) ; else declare function f();",
        "label: declare function f();",
    ] {
        assert_eq!(acorn_stops_at(text, SourceType::ts()), None, "{text:?}");
    }
}

#[test]
fn a_function_declared_in_a_block_is_read() {
    for text in ["if (true) { function g() {} }", "lbl: { function g() {} }"] {
        assert_eq!(acorn_stops_at(text, SourceType::mjs()), None, "{text:?}");
    }
}

#[test]
fn each_rejection_stops_acorn_where_upstream_does() {
    let javascript = SourceType::mjs();
    let typescript = SourceType::ts();
    let unexpected = "Unexpected token";
    for (text, source_type, message, at) in [
        ("using x = y;", javascript, unexpected, 6),
        (
            "async function f() { await using x = y; }",
            javascript,
            unexpected,
            33,
        ),
        ("import defer * as x from 'a';", javascript, unexpected, 13),
        ("import source x from 'a';", javascript, unexpected, 14),
        (
            "import a from 'a' assert { type: 'json' };",
            javascript,
            unexpected,
            18,
        ),
        ("@dec class C {}", javascript, "Unexpected character '@'", 0),
        ("class C { accessor x = 1; }", javascript, unexpected, 19),
        (
            "class C { override m() {} }",
            typescript,
            concat!(
                "This member cannot have an 'override' modifier because its containing class ",
                "does not extend another class."
            ),
            10,
        ),
        (
            "export declare global { }",
            typescript,
            "'export declare' must be followed by an ambient declaration.",
            15,
        ),
    ] {
        assert_eq!(
            acorn_stops_at(text, source_type),
            Some((message.to_owned(), at)),
            "{text:?}"
        );
    }
}

#[test]
fn acorn_typescript_reads_a_type_alias_named_as_or_satisfies_as_an_operator() {
    // Svelte 5.63.0 rejects each in a component, at the token after the name.
    for (text, at) in [
        ("type satisfies = 1;", 15),
        ("type as = 1;", 8),
        ("type satisfies<T> = T;", 14),
        ("{ type as = 1; }", 10),
        ("function f() { type as = 1; }", 23),
        ("declare namespace N { type as = 1; }", 30),
    ] {
        assert_eq!(
            acorn_stops_at(text, SourceType::ts()),
            Some(("Unexpected token".to_owned(), at)),
            "{text:?}"
        );
    }
    // Svelte 5.63.0 compiles each.
    for text in [
        "export type as = 1;",
        "declare type satisfies = 1;",
        "interface as {}",
        "type T<satisfies> = satisfies;",
    ] {
        assert_eq!(acorn_stops_at(text, SourceType::ts()), None, "{text:?}");
    }
}

#[test]
fn acorn_counts_the_parameters_of_an_accessor_with_type_parameters() {
    const GET: &str = "getter should have no params";
    const SET: &str = "setter should have exactly one param";
    const REST: &str = "Setter cannot use rest params";
    for (text, expected) in [
        ("class C { set m<T>() {} }", Some((SET, 18))),
        ("class C { set m<T>(a, b) {} }", Some((SET, 18))),
        ("class C { get m<T>(a) { return 1; } }", Some((GET, 18))),
        ("class C { static set m<T>() {} }", Some((SET, 25))),
        ("class C { set m<T>(...a) {} }", Some((REST, 19))),
        ("const o = { set m<T>() {} };", Some((SET, 20))),
        ("const o = { get m<T>(a) { return 1; } };", Some((GET, 20))),
        ("class C { set m<T>(v) {} }", None),
        ("class C { get m<T>() { return 1; } }", None),
        ("class C { set m<T>(a = 1) {} }", None),
        ("const o = { set m<T>(v) {} };", None),
    ] {
        // Svelte leaves an accessor's type parameters to acorn-typescript, which reads them.
        static TYPE_PARAMETERS: &[&str] = &["1094"];
        let found = acorn_stops_leaving(text, SourceType::ts(), &TYPE_PARAMETERS);
        let expected = expected.map(|(message, at)| (message.to_owned(), at));
        assert_eq!(found, expected, "{text:?}");
    }
}
