//! A namespace below the top level of a component's script: acorn-typescript reads it in any
//! statement position, and upstream refuses one with values as it does at the top level.

use rsvelte_svelte_compile::{CompileOptions, compile};

/// A TypeScript script, and the code and offset in it of what svelte 5.63.0 raises in runes
/// mode, or `None` where it compiles.
const CASES: &[(&str, Option<(&str, u32)>)] = &[
    (
        "{ namespace N { export const a = 1; } }",
        Some(("typescript_invalid_feature", 2)),
    ),
    (
        "if (1) { namespace N { const a = 1; } }",
        Some(("typescript_invalid_feature", 9)),
    ),
    (
        "function f() { namespace N { export const a = 1; } }",
        Some(("typescript_invalid_feature", 15)),
    ),
    (
        "if (1) namespace N { export const a = 1; }",
        Some(("typescript_invalid_feature", 7)),
    ),
    (
        "{ declare namespace N { const a: number; } }",
        Some(("typescript_invalid_feature", 2)),
    ),
    ("{ namespace N {} }", None),
    ("{ namespace N { export type T = 1; } }", None),
    ("label: namespace N {}", None),
    ("{ declare module \"m\" {} }", None),
];

/// Template code, and the code and offset in it of what svelte 5.63.0 raises in runes mode, or
/// `None` where it compiles: upstream walks the template as it walks the scripts.
const TEMPLATE_CASES: &[(&str, Option<(&str, u32)>)] = &[
    (
        "{(() => { namespace N { export const a = 1; } return N.a; })()}",
        Some(("typescript_invalid_feature", 10)),
    ),
    (
        "{(() => { if (1) namespace N { export const a = 1; } })()}",
        Some(("typescript_invalid_feature", 17)),
    ),
    (
        "<p title={(() => { namespace N { export const a = 1; } return N.a; })()}></p>",
        Some(("typescript_invalid_feature", 19)),
    ),
    (
        "{@const f = () => { namespace N { export const a = 1; } }}",
        Some(("typescript_invalid_feature", 20)),
    ),
    (
        "{(() => { enum E { A } return E.A; })()}",
        Some(("typescript_invalid_feature", 10)),
    ),
    ("{(() => { namespace N {} return 1; })()}", None),
    (
        "{(() => { namespace N { export type T = 1; } return 1; })()}",
        None,
    ),
];

#[test]
fn acorn_typescript_reads_a_namespace_below_the_top_level() {
    let open = "<script lang=\"ts\">";
    for &(script, expected) in CASES {
        let source = format!("{open}{script}</script>");
        let raised = compile(&source, &CompileOptions::default())
            .err()
            .map(|error| {
                let (code, _, at) = super::outcomes::raised(&error);
                (code, at)
            });
        let expected = expected.map(|(code, at)| {
            let (code, _, at) = super::outcomes::official(code, "", at + open.len() as u32);
            (code, at)
        });
        assert_eq!(raised, expected, "{source}");
    }
}

#[test]
fn upstream_refuses_a_namespace_with_values_in_the_template() {
    let open = "<script lang=\"ts\"></script>\n";
    for &(template, expected) in TEMPLATE_CASES {
        let source = format!("{open}{template}");
        let raised = compile(&source, &CompileOptions::default())
            .err()
            .map(|error| {
                let (code, _, at) = super::outcomes::raised(&error);
                (code, at)
            });
        let expected = expected.map(|(code, at)| {
            let (code, _, at) = super::outcomes::official(code, "", at + open.len() as u32);
            (code, at)
        });
        assert_eq!(raised, expected, "{source}");
    }
}

#[test]
fn upstream_refuses_the_templates_feature_before_the_scripts() {
    // svelte 5.63.0 raises each at the template's enum.
    for (source, at) in [
        (
            "<script lang=\"ts\">enum S { A }</script>\n{(() => { enum E { A } })()}",
            50,
        ),
        (
            "<script lang=\"ts\" module>enum S { A }</script>\n{(() => { enum E { A } })()}",
            57,
        ),
        (
            "{(() => { enum E { A } })()}\n<script lang=\"ts\">enum S { A }</script>",
            10,
        ),
    ] {
        let raised = compile(source, &CompileOptions::default())
            .err()
            .map(|error| {
                let (code, _, at) = super::outcomes::raised(&error);
                (code, at)
            });
        let (code, _, at) = super::outcomes::official("typescript_invalid_feature", "", at);
        assert_eq!(raised, Some((code, at)), "{source}");
    }
}
