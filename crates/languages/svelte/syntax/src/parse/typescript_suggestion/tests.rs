/// The code of the error `parse` raises, and its offset.
fn rejected(source: &str) -> (String, u32) {
    let error = crate::parse::parse(source).expect_err(source);
    (error.code.to_string(), error.span.start_offset)
}

#[test]
fn a_javascript_component_that_parses_as_typescript_is_a_javascript_error() {
    // Svelte 5.62.0 suggests `lang="ts"` with a `js_parse_error` where its parser stopped.
    for (source, at) in [
        ("<p>{x as any}</p>", 6),
        ("{x satisfies T}", 3),
        ("{x!}", 2),
        ("<script>let x: number = 1;</script>", 13),
    ] {
        assert_eq!(
            rejected(source),
            ("js_parse_error".to_owned(), at),
            "{source}"
        );
    }
}

#[test]
fn a_component_that_does_not_parse_as_typescript_keeps_its_error() {
    // From svelte 5.62.0: the TypeScript reading fails too, or the component is TypeScript, or it
    // holds no TypeScript.
    for (source, at) in [
        ("{x as any}<div>", 3),
        ("{x as any}{y as}", 3),
        ("{x as any}<style>p{</style>", 3),
        ("<script lang=\"ts\"></script>{x y}", 30),
        ("{x y}", 3),
    ] {
        assert_eq!(
            rejected(source),
            ("expected_token".to_owned(), at),
            "{source}"
        );
    }
}
