//! A snippet's parameters and type parameters, which svelte reads with acorn from their opening
//! token, so a bracket inside a literal or a comment does not end them.

use rsvelte_svelte_syntax::parse::parse;

const TYPESCRIPT_SCRIPT: &str = "<script lang=\"ts\"></script>";

#[test]
fn a_bracket_inside_a_literal_or_a_comment_stays_in_the_list() {
    // Each compiles with svelte 5.62.0.
    for source in [
        "{#snippet row(a = ')')}<p>{a}</p>{/snippet}".to_owned(),
        "{#snippet row(a /* ) */)}<p>{a}</p>{/snippet}".to_owned(),
        "{#snippet row(a // )\n)}<p>{a}</p>{/snippet}".to_owned(),
        "{#snippet row(a = /\\)/)}<p>{a}</p>{/snippet}".to_owned(),
        "{#snippet row(a = `)`)}<p>{a}</p>{/snippet}".to_owned(),
        "{#snippet row(a = \"(\")}<p>{a}</p>{/snippet}".to_owned(),
        format!(
            "{TYPESCRIPT_SCRIPT}{{#snippet row(cb: (x: ')') => void)}}<p>{{cb}}</p>{{/snippet}}"
        ),
        format!("{TYPESCRIPT_SCRIPT}{{#snippet foo<T extends '>'>(x: T)}}<p>{{x}}</p>{{/snippet}}"),
    ] {
        if let Err(error) = parse(&source) {
            panic!("{source:?}: {} at {}", error.code, error.span.start_offset);
        }
    }
}

#[test]
fn a_header_acorn_cannot_read_fails_where_acorn_stops() {
    // What svelte 5.62.0 reports, in bytes of each source.
    for (source, code, at) in [
        (
            format!(
                "{TYPESCRIPT_SCRIPT}{{#snippet foo<T extends \"abc>(x: T)}}<p>{{x}}</p>{{/snippet}}"
            ),
            "js_parse_error",
            51,
        ),
        (
            format!("{TYPESCRIPT_SCRIPT}{{#snippet s<}}x{{/snippet}}"),
            "js_parse_error",
            39,
        ),
        (
            "{#snippet children(hi{/snippet}".to_owned(),
            "js_parse_error",
            21,
        ),
        (
            "{#snippet row(a b = \")\")}<p>{a}</p>{/snippet}".to_owned(),
            "js_parse_error",
            16,
        ),
        ("{#snippet row(a".to_owned(), "unexpected_eof", 15),
        (
            "{#snippet row(this)}{/snippet}".to_owned(),
            "js_parse_error",
            14,
        ),
    ] {
        let error = parse(&source).expect_err(&source);
        assert_eq!(
            (&*error.code, error.span.start_offset),
            (code, at),
            "{source:?}"
        );
    }
}
