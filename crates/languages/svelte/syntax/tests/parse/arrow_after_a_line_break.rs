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

#[test]
fn a_typed_head_acorn_takes_no_arrow_after_is_an_expression() {
    // What svelte 5.63.0 reports, in bytes after the script, in both parsers.
    for (source, code, at) in [
        // The type parameters of a type assertion too, and others.
        ("{<T>(a: T)\n=> a}", "expected_token", 11),
        ("{<T>(a: T): U\n=> a}", "expected_token", 10),
        ("{<T>()\n=> a}", "expected_token", 4),
        ("{const f = <T>(a: T)\n=> a}", "expected_token", 21),
        ("{const f = 1, g = (a: T)\n=> a}", "expected_token", 25),
        (
            "{const f = x as A<B, C> || (a: T)\n=> a}",
            "expected_token",
            34,
        ),
        // The end of a longer expression.
        ("{x, (a: T)\n=> a}", "expected_token", 11),
        ("{() => (a: T): U\n=> a}", "expected_token", 13),
        ("{() => async (a: T)\n=> a}", "expected_token", 20),
        (
            "{#if z}{@const c = x, (a: T)\n=> a}{c}{/if}",
            "const_tag_invalid_expression",
            19,
        ),
        (
            "{#each x, (a: T)\n=> a as e}y{/each}",
            "expected_identifier",
            10,
        ),
        ("{#each <T,>(a)\n=> a}y{/each}", "expected_token", 15),
        // Heads oxc cannot read because no arrow may start there.
        ("{x + (a: T)\n=> a}", "expected_token", 12),
        ("{x + <T,>(a)\n=> a}", "expected_token", 9),
        ("{x + async <T,>(a)\n=> a}", "expected_token", 19),
        ("{await (a: T) => a}", "expected_token", 14),
        // Type parameters before an arrow whose body does not parse.
        ("{<T>(a: T) => +}", "expected_token", 11),
        ("{<T,>(a) => +}", "expected_token", 5),
        // A `this` and a lone `?`.
        ("{(this: T)\n=> a}", "expected_token", 11),
        ("{(a?)\n=> a}", "expected_token", 6),
        // An `async` a line break ends.
        ("{async\n(a: T) => a}", "expected_token", 14),
        ("{async\n(a: T): U => a}", "expected_token", 13),
        ("{async\n<T>(a: T) => a}", "expected_token", 17),
        ("{async\n<T,>(a) => a}", "expected_token", 15),
        // acorn-typescript reads these angle brackets as comparisons, and not as a call's.
        (
            "{@render async <T>(a)\n=>}",
            "render_tag_invalid_expression",
            9,
        ),
        (
            "{@render async\n<T>(a: T) => a}",
            "render_tag_invalid_expression",
            9,
        ),
        ("{@render async\n<T>(a) => a}", "expected_token", 22),
        ("{async <T, U>(a) => +}", "expected_token", 17),
        // They end before a constraint.
        ("{async <T extends U>(a) => +}", "expected_token", 10),
        ("{x + async <T extends U>(a) => a}", "expected_token", 14),
        (
            "{async\n<T extends U = V>(a: T) => a}",
            "expected_token",
            10,
        ),
        // An `as` whose type does not parse, though a comma follows it.
        ("{#each x as T>, b}y{/each}", "expected_token", 13),
        ("{#each x as U + as (T, b}y{/each}", "expected_token", 14),
        // An arrow without a body.
        ("{(a: T)\n=>}", "expected_token", 8),
        ("{const a = (b)\n=>}", "expected_token", 15),
        ("{x + (a: T)\n=>}", "expected_token", 12),
    ] {
        let script = "<script lang=\"ts\"></script>";
        let source = format!("{script}{source}");
        for (parser, error) in [
            ("modern", parse(&source).err()),
            ("loose", parse_loose(&source).err()),
        ] {
            let error = error.unwrap_or_else(|| panic!("{parser} {source:?} parses"));
            assert_eq!(
                (
                    &*error.code,
                    error.span.start_offset as usize - script.len()
                ),
                (code, at),
                "{parser} {source:?}"
            );
        }
    }
}

#[test]
fn acorn_fails_in_a_head_that_is_no_expression() {
    for source in [
        "{()\n=> a}",
        "{x + (...r)\n=> a}",
        "{f((a: T)\n=> a)}",
        "{f((a: T): U\n=> a)}",
        "{async <T,>(a)\n=>}",
        "{async <T>()\n=>}",
        "{<T>(a: T) => b, +}",
        "{(a: T) => +}",
        "{const f = x, (a)\n=> a}",
        "{const f = x, async <T>(a)\n=> a}",
        "{async\n<T>(...r: T[]) => a}",
        "{const f = async\n<T extends U = V>(a: T): Promise<T> => a}",
        "{const f = async <T, U>(a)\n=>}",
        "{const f = 1, g = async <T, U>(a)\n=>}",
        "{const f = x, b || (a: T)\n=> a}",
        "{const f = x, b: A<B, C> (a: T)\n=> a}",
        "{f(<T,>(a)\n=> a)}",
        "{f(<T, U extends T>(a: T): U\n=> a)}",
        "{const f = async\n(a: T) => a}",
    ] {
        let source = format!("<script lang=\"ts\"></script>{source}");
        let error = parse(&source).expect_err("modern fails");
        assert_eq!(&*error.code, "js_parse_error", "{source:?}");
        assert!(parse_loose(&source).is_ok(), "loose {source:?}");
    }
}

#[test]
fn a_comma_after_the_last_type_argument_parses() {
    for source in [
        "{f<T,>(a)}",
        "{new F<T, U,>()}",
        "{x as A<T,>}",
        "{async\n<T,>(a)}",
    ] {
        let source = format!("<script lang=\"ts\"></script>{source}");
        assert!(parse(&source).is_ok(), "{source:?}");
    }
    let source = "<script lang=\"ts\">class A implements B, {}</script>";
    parse(source).expect_err("no comma ends the implemented types");
}

#[test]
fn an_each_block_goes_on_from_no_as_where_the_error_is_not_in_its_type() {
    for head in [
        "x as T, +",
        "x as T, b +",
        "x as T, (",
        "a || (b\nas X) as e",
        "x as T, a > b +",
        "x as T ? a : +",
        "a || x as T || (b\nas X)",
        "x as T, f(a, b) +",
    ] {
        let source = format!("<script lang=\"ts\"></script>{{#each {head}}}y{{/each}}");
        let error = parse(&source).expect_err("modern fails");
        assert_eq!(&*error.code, "js_parse_error", "{source:?}");
        assert!(parse_loose(&source).is_ok(), "loose {source:?}");
    }
    for pattern in [
        "{ a, b = 1 }",
        "{ a = () => 1, b = 2 }",
        "{ a = \"}\", b = 1 }",
    ] {
        let source = format!("<script lang=\"ts\"></script>{{#each x as {pattern}, i}}y{{/each}}");
        parse(&source).expect("the comma in the pattern is the pattern's");
    }
}

#[test]
fn the_loose_each_block_reads_a_broken_assertion_in_brackets_as_unread() {
    for (head, comments) in [
        ("(a\nas T)", vec![]),
        ("(a\nas T).b", vec![]),
        ("f(a\nas T)", vec![]),
        ("(a /* c\nd */ as T)", vec![(38, 47)]),
        ("(a // c\nas T)", vec![(38, 42)]),
    ] {
        let source = format!("<script lang=\"ts\"></script>\n{{#each {head} as x}}{{/each}}");
        parse(&source).expect_err("modern fails");
        let component = parse_loose(&source).expect("the loose parser reads it");
        let read = component.javascript.comments().iter();
        let read: Vec<_> = read.map(|c| (c.span.start, c.span.end)).collect();
        assert_eq!(read, comments, "{source:?}");
    }
}

#[test]
fn many_names_in_angle_brackets_are_read_in_time_linear_in_their_number() {
    let names = |n: usize| {
        (0..n)
            .map(|i| format!("T{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let sources = [
        |names: &str| format!("{{const f = <{names}>(a: T)\n=> a}}"),
        |names: &str| format!("{{const f = x as A<{names}> || (...a)\n=> a}}"),
        |names: &str| format!("{{#each x as A<{names}> +}}y{{/each}}"),
        |names: &str| format!("{{#each x as A<{names}>, +}}y{{/each}}"),
    ];
    let seconds = |source: &str| {
        let started = std::time::Instant::now();
        parse(source).expect_err(&source[..60]);
        started.elapsed().as_secs_f64()
    };
    for source in sources {
        let source = |n: usize| format!("<script lang=\"ts\"></script>{}", source(&names(n)));
        let (short, long) = (source(2000), source(8000));
        let (mut short_time, mut long_time) = (f64::MAX, f64::MAX);
        for _ in 0..5 {
            short_time = short_time.min(seconds(&short));
            long_time = long_time.min(seconds(&long));
        }
        // Four times the names take about four times as long; reading again per comma, sixteen.
        assert!(
            long_time < 8.0 * short_time,
            "{}: 2000 took {short_time} s, 8000 took {long_time} s",
            &short[27..60]
        );
    }
}
