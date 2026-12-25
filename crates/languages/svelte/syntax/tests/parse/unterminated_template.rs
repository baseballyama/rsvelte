//! Where acorn reports a template literal that never closes.

use rsvelte_svelte_syntax::parse::parse;

#[test]
fn an_unterminated_template_is_reported_at_its_open_part() {
    // What svelte 5.62.0 reports: the first character after the `` ` `` or `}` that opens the part.
    for (source, at) in [
        ("{`abc}", 2),
        ("{`a${b}c}", 7),
        ("{`a${b}c${d}}", 12),
        ("{`}", 2),
        ("{`a${b`}", 7),
        ("<script>let a = `x${y}z</script>", 22),
        ("<script lang=\"ts\">let a: `x = 1</script>", 26),
    ] {
        let error = parse(source).expect_err(source);
        assert_eq!(
            (
                &*error.code,
                error.message.lines().next(),
                error.span.start_offset
            ),
            ("js_parse_error", Some("Unterminated template"), at),
            "{source:?}"
        );
    }
}
