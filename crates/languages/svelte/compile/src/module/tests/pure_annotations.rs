//! A `@__PURE__` mark, which upstream's printer places by its position as any other comment.

use super::*;

#[test]
fn a_pure_mark_is_placed_and_dropped_as_a_comment() {
    // Svelte 5.63.0's `compileModule`.
    for (source, kept) in [
        ("export const a = /* @__PURE__ */ h();\n", false),
        (
            "import { h } from 'x';\nexport const a = /* @__PURE__ */ h();\n",
            false,
        ),
        (
            "const z = 1;\nexport const a = /* @__PURE__ */ h();\n",
            false,
        ),
        (
            "export const a = /* x */ h(), b = /* @__PURE__ */ h();\n",
            false,
        ),
        (
            "function h() {}\nexport const a = /* @__PURE__ */ h();\n",
            true,
        ),
        (
            "function f() {\n\tconst a = /* @__PURE__ */ h();\n\treturn a;\n}\n",
            true,
        ),
    ] {
        for target in [Target::Client, Target::Server] {
            let javascript = compile("a.svelte.js", source, target);
            assert_eq!(
                javascript.contains("@__PURE__"),
                kept,
                "{source:?}\n{javascript}"
            );
        }
    }
}
