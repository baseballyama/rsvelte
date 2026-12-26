//! A type assertion in JavaScript ends acorn's expression at its keyword, before any lexer error
//! after it: in a template svelte raises `expected_token` there.

use super::outcomes::{Outcome, assert_component_outcomes};

/// Each component and what svelte 5.63.0 raises in runes mode.
const CASES: &[(&str, Outcome<'_>)] = &[
    (
        "<p>{x as 0b12}</p>",
        Some(("expected_token", "Expected token }", 6)),
    ),
    ("{x as 1x}", Some(("expected_token", "Expected token }", 3))),
    (
        "{x satisfies 0b12}",
        Some(("expected_token", "Expected token }", 3)),
    ),
    (
        "{x as \"abc}",
        Some(("expected_token", "Expected token }", 3)),
    ),
    (
        "{x as \\u00}",
        Some(("expected_token", "Expected token }", 3)),
    ),
    ("{x as #}", Some(("expected_token", "Expected token }", 3))),
    (
        "{x as any + 1x}",
        Some(("expected_token", "Expected token }", 3)),
    ),
    (
        "{x satisfies any + 1x}",
        Some(("expected_token", "Expected token }", 3)),
    ),
    (
        "<p>{x as any}</p>",
        Some((
            "js_parse_error",
            "Unexpected token (did you forget to add `lang=\"ts\"`?)",
            6,
        )),
    ),
    ("{x! + 1x}", Some(("expected_token", "Expected token }", 2))),
    (
        "{f<A>(1x)}",
        Some(("js_parse_error", "Identifier directly after number", 7)),
    ),
    (
        "{(a: number) => 1x}",
        Some(("js_parse_error", "Unexpected token", 3)),
    ),
    (
        "{as + 1x}",
        Some(("js_parse_error", "Identifier directly after number", 7)),
    ),
    (
        "{a(as) + 1x}",
        Some(("js_parse_error", "Identifier directly after number", 10)),
    ),
    (
        "<script>let q = x as 1x;</script>",
        Some(("js_parse_error", "Unexpected token", 18)),
    ),
    (
        "<script>let q = x satisfies 1x;</script>",
        Some(("js_parse_error", "Unexpected token", 18)),
    ),
    (
        "<script>let q = x as any + 1x;</script>",
        Some(("js_parse_error", "Unexpected token", 18)),
    ),
    (
        "<script>let q = x as \"abc;</script>",
        Some(("js_parse_error", "Unexpected token", 18)),
    ),
    (
        "<script>if (as) as = 1x;</script>",
        Some(("js_parse_error", "Identifier directly after number", 22)),
    ),
    (
        "<script>import { a as b } from 'a'; let c = 1x;</script>",
        Some(("js_parse_error", "Identifier directly after number", 45)),
    ),
    (
        "<script>let q = x\nas 1x;</script>",
        Some(("js_parse_error", "Identifier directly after number", 22)),
    ),
    (
        "<script>let q = x as any;</script>",
        Some((
            "js_parse_error",
            "Unexpected token (did you forget to add `lang=\"ts\"`?)",
            18,
        )),
    ),
    (
        "<script lang=\"ts\">let q = x as 1x;</script>",
        Some(("js_parse_error", "Identifier directly after number", 32)),
    ),
    (
        "<script lang=\"ts\">let q = x as any + 1x;</script>",
        Some(("js_parse_error", "Identifier directly after number", 38)),
    ),
    (
        "<script lang=\"ts\">let q = x satisfies 0b12;</script>",
        Some(("js_parse_error", "Unexpected token", 41)),
    ),
    ("<script lang=\"ts\">let q = x as any;</script>", None),
    (
        "{#if x as 1x}{/if}",
        Some(("expected_token", "Expected token }", 7)),
    ),
    (
        "<div class={x as 1x}></div>",
        Some(("expected_token", "Expected token }", 14)),
    ),
    (
        "<script module>export const q = x as 1x;</script>",
        Some(("js_parse_error", "Unexpected token", 34)),
    ),
];

#[test]
fn a_type_assertion_in_javascript_stops_acorn_before_a_lexer_error() {
    assert_component_outcomes(CASES);
}
