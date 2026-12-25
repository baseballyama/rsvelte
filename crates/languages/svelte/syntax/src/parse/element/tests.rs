use crate::parse::{parse, parse_as_svelte_eslint_parser};

#[test]
fn a_self_closing_block_at_the_root_is_an_element_to_svelte_eslint_parser() {
    for source in [
        "<style />",
        "<p>x</p>\n<style lang=\"scss\" />",
        "<script foo=\"b\"/>",
        "<script lang=\"ts\" />",
        "<script a='/>' b=c />",
    ] {
        parse(source).expect_err(source);
        let component = parse_as_svelte_eslint_parser(source).expect(source);
        assert!(
            component.instance.is_none() && component.style.is_none(),
            "{source}"
        );
    }
}

#[test]
fn a_block_svelte_eslint_parser_does_not_rewrite_stays_one() {
    // Without whitespace after the name it does not match the tag at all.
    parse_as_svelte_eslint_parser("<style/>").expect_err("throws");
    let component =
        parse_as_svelte_eslint_parser("<script>let a = '<style />';</script>").expect("parses");
    assert!(component.instance.is_some());
    let component = parse_as_svelte_eslint_parser("<style a=\"/>\"></style>").expect("parses");
    assert!(component.style.is_some());
}

#[test]
fn a_tag_name_ends_at_any_ecmascript_whitespace() {
    use super::peek_tag_name;
    assert_eq!(peek_tag_name("div class>"), "div");
    assert_eq!(peek_tag_name("div/>"), "div");
    assert_eq!(peek_tag_name("dïv>"), "dïv");
    assert_eq!(peek_tag_name("div\u{A0}a>"), "div");
    assert_eq!(peek_tag_name("div\u{3000}a>"), "div");
    assert_eq!(peek_tag_name("div\u{85}a>"), "div\u{85}a");
    assert_eq!(peek_tag_name("div"), "div");
}

#[test]
fn a_svelte_element_without_a_this_value_is_rejected_where_svelte_parses_it() {
    // What svelte 5.62.0's `parse` gives, in bytes of each source.
    for (source, span) in [
        ("<svelte:element />", (0, 0)),
        ("<svelte:element bind:this={el} />", (0, 0)),
        ("<p><svelte:element this /></p>", (19, 23)),
        ("<svelte:element this this=\"div\" />", (16, 20)),
    ] {
        let error = parse(source).expect_err(source);
        assert_eq!(
            (
                error.code.as_ref(),
                error.span.start_offset,
                error.span.end_offset
            ),
            ("svelte_element_missing_this", span.0, span.1),
            "{source}"
        );
        assert!(error.kept().is_some(), "{source}");
    }
    for source in [
        "<svelte:element this={x} />",
        "<svelte:element this=\"div\" this />",
    ] {
        parse(source).expect(source);
    }
}

#[test]
fn an_error_on_a_start_tags_attributes_keeps_the_tree_and_is_raised_in_document_order() {
    // What svelte 5.62.0's `parse` gives; the tree is whole unless a later error stops the parse.
    for (source, code, at, kept) in [
        (
            "<svelte:component />",
            "svelte_component_missing_this",
            0,
            true,
        ),
        (
            "<svelte:component this=\"x\" />",
            "svelte_component_invalid_this",
            18,
            true,
        ),
        (
            "<svelte:element />{",
            "svelte_element_missing_this",
            0,
            false,
        ),
        (
            "<svelte:element /><style>a{</style>",
            "svelte_element_missing_this",
            0,
            true,
        ),
        (
            "<style>a{</style><svelte:element />",
            "unexpected_eof",
            35,
            true,
        ),
        (
            "<svelte:element /><svelte:options foo />",
            "svelte_element_missing_this",
            0,
            true,
        ),
    ] {
        let error = parse(source).expect_err(source);
        assert_eq!(
            (
                error.code.as_ref(),
                error.span.start_offset,
                error.kept().is_some()
            ),
            (code, at, kept),
            "{source}"
        );
    }
}
