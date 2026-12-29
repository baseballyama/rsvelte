//! acorn reads no arrow after a line break, so the expression before it ends there, before a
//! typed head's return type or type parameters: a template then fails where it expects its `}`,
//! in the loose parser too, and a script at the arrow.

use rsvelte_svelte_syntax::parse::{parse, parse_loose};

#[test]
fn an_arrow_after_a_line_break_ends_the_expression_before_it() {
    // What svelte 5.63.0 reports, in bytes of each source.
    for (source, code, at) in [
        ("{(a)\n=> a}", "expected_token", 5),
        ("{(a) // c\n=> a}", "expected_token", 10),
        ("{a\u{2028}=> a}", "expected_token", 5),
        (
            "<button onclick={(a) // c\n=> f(a)}></button>",
            "expected_token",
            26,
        ),
        (
            "<script>const f = (a)\n=> a;</script>",
            "js_parse_error",
            22,
        ),
        ("{const f = (a)\n=> a}", "expected_token", 15),
        (
            "<script lang=\"ts\"></script>{(a: T): U\n=> a}",
            "expected_token",
            34,
        ),
        (
            "<script lang=\"ts\"></script>{<T,>(a: T)\n=> a}",
            "expected_token",
            32,
        ),
        (
            "<script lang=\"ts\"></script>{(a: T)\n=> a}",
            "expected_token",
            35,
        ),
        (
            "<script lang=\"ts\"></script>{const f = (a: T)\n=> a}",
            "expected_token",
            45,
        ),
    ] {
        for (parser, error) in [
            ("modern", parse(source).err()),
            ("loose", parse_loose(source).err()),
        ] {
            let error = error.unwrap_or_else(|| panic!("{parser} {source:?} parses"));
            assert_eq!(
                (&*error.code, error.span.start_offset),
                (code, at),
                "{parser} {source:?}"
            );
        }
    }
}

#[test]
fn the_loose_parser_keeps_the_comments_acorn_read_before_it_failed() {
    let component = parse_loose("{() /* c\nd */ => a}").expect("the loose parser reads it");
    let comments = component.javascript.comments().iter();
    let comments: Vec<_> = comments.map(|c| (c.span.start, c.span.end)).collect();
    assert_eq!(comments, [(4, 13)]);
    let component =
        parse_loose("{const f = () /* c\nd */ => a}").expect("the loose parser reads it");
    let comments = component.javascript.comments().iter();
    let comments: Vec<_> = comments.map(|c| (c.span.start, c.span.end)).collect();
    assert_eq!(comments, [(14, 23)]);
}

#[test]
fn the_loose_parser_keeps_the_comments_oxc_read_before_it_stopped() {
    // oxc stops on these after the comment and makes no tree; svelte's loose parser keeps it.
    for operator in ["as T", "satisfies T", "!"] {
        let source = format!("<script lang=\"ts\"></script>{{(a /* c\nd */ {operator})}}");
        let component = parse_loose(&source).expect("the loose parser reads it");
        let comments = component.javascript.comments().iter();
        let comments: Vec<_> = comments.map(|c| (c.span.start, c.span.end)).collect();
        assert_eq!(comments, [(31, 40)], "{source:?}");
    }
    // Without TypeScript, oxc stops at the `<`.
    for (source, comment) in [
        ("{f(/* c */ <T>(a) => a)}", (3, 10)),
        ("{f(async /* c */ <T>(a) => a)}", (9, 16)),
    ] {
        let component = parse_loose(source).expect("the loose parser reads it");
        let comments = component.javascript.comments().iter();
        let comments: Vec<_> = comments.map(|c| (c.span.start, c.span.end)).collect();
        assert_eq!(comments, [comment], "{source:?}");
    }
}

#[test]
fn an_async_generic_arrow_after_a_line_break_parses() {
    for head in [
        "async <T>(a: T)",
        "async <T>(a)",
        "async <T>()",
        "async <T>(a: T): Promise<T>",
    ] {
        let source = format!("<script lang=\"ts\"></script>{{{head}\n=> a}}");
        assert!(parse(&source).is_ok(), "modern {source:?}");
        assert!(parse_loose(&source).is_ok(), "loose {source:?}");
    }
}

#[test]
fn acorn_fails_at_an_arrow_after_async_and_a_bare_parameter() {
    for source in [
        "{async a\n=> a}",
        "<script lang=\"ts\"></script>{async a\n=> { return a }}",
        "<button onclick={() => async a\n=> a}></button>",
        "{#if z}{@const c = async a\n=> a}{c}{/if}",
    ] {
        let error = parse(source).expect_err("modern fails");
        assert_eq!(&*error.code, "js_parse_error", "{source:?}");
        assert!(parse_loose(source).is_ok(), "loose {source:?}");
    }
}
