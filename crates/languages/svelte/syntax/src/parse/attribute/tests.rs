use crate::parse::parse;

#[test]
fn a_value_left_open_at_a_self_closing_tag_misses_its_closing_token_there() {
    // What svelte 5.59.1's `parse` gives, in bytes of each source.
    for (source, at) in [
        ("<Component test={ />", 19),
        ("<Component test={{a:1} />", 24),
    ] {
        let error = parse(source).expect_err(source);
        assert_eq!(
            (
                error.code.as_ref(),
                error.span.start_offset,
                error.span.end_offset
            ),
            ("expected_token", at, at),
            "{source}"
        );
    }
}
