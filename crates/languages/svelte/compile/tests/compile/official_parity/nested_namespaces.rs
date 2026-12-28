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
