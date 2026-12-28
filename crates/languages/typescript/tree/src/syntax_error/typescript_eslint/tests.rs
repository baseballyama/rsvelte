use std::borrow::Cow;

use oxc_span::SourceType;
use rsvelte_kernel::source::positions::Span;

use crate::Tree;

fn thrown_at(error: &crate::SyntaxError) -> u32 {
    error.typescript_eslint_offset()
}

/// What typescript-eslint throws for `text`, a TypeScript program, and at which byte.
fn thrown(text: &str) -> Option<(String, u32)> {
    thrown_as(text, SourceType::ts())
}

fn thrown_as(text: &str, source_type: SourceType) -> Option<(String, u32)> {
    let mut thrown = None;
    let parsed = Tree::build(text, |builder| {
        let range = Span::new(0, text.len() as u32);
        builder.program(range, source_type).map_err(|error| {
            thrown = error
                .typescript_eslint_message()
                .map(|message| (message.into_owned(), thrown_at(&error)));
            error.into()
        })
    });
    assert!(parsed.is_err(), "{text:?} parses");
    thrown
}

#[test]
fn a_missing_token_is_the_token_tsc_expected_where_it_reads_the_next() {
    for (text, message, at) in [
        ("foo(;", "')' expected.", 4),
        ("foo(a b);", "',' expected.", 6),
        ("let a = 1 let b = 2;", "',' expected.", 10),
        ("a = b c;", "';' expected.", 6),
        ("const a = {", "'}' expected.", 11),
    ] {
        assert_eq!(thrown(text), Some((message.to_owned(), at)), "{text:?}");
    }
}

#[test]
fn a_token_that_cannot_start_an_expression_or_a_type_is_where_one_is_expected() {
    assert_eq!(
        thrown("let a = ;"),
        Some(("Expression expected.".to_owned(), 8))
    );
    assert_eq!(
        thrown("const q = (;"),
        Some(("Expression expected.".to_owned(), 11))
    );
    assert_eq!(
        thrown("let a: = 1;"),
        Some(("Type expected.".to_owned(), 7))
    );
}

#[test]
fn a_lone_name_before_a_token_on_its_line_is_an_unknown_keyword() {
    assert_eq!(
        thrown("assert { a: 1 };"),
        Some((
            "Unknown keyword or identifier. Did you mean 'asserts'?".to_owned(),
            0
        ))
    );
    for (text, suggestion) in [
        ("interfaceFoo {}", "interface"),
        ("functionabcdef {}", "function abcdef"),
        ("constructorabcdef x", "const ructorabcdef"),
    ] {
        let message = format!("Unknown keyword or identifier. Did you mean '{suggestion}'?");
        assert_eq!(thrown(text), Some((message, 0)), "{text:?}");
    }
    assert_eq!(
        thrown("zzz yyy;"),
        Some(("Unexpected keyword or identifier.".to_owned(), 0))
    );
}

#[test]
fn a_quoted_name_fills_the_message() {
    assert_eq!(
        thrown("class A { declare constructor() {} }"),
        Some((
            "'declare' modifier cannot appear on class elements of this kind.".to_owned(),
            10
        ))
    );
    assert_eq!(
        thrown("interface I { public a: string }"),
        Some((
            "'public' modifier cannot appear on a type member".to_owned(),
            14
        ))
    );
}

#[test]
fn an_optional_chain_after_new_names_the_callee_as_written() {
    for (text, callee, at) in [
        ("new a?.b!`c`;", "a", 5),
        ("new a.b?.c;", "a.b", 7),
        ("new a['x']?.b;", "a['x']", 10),
        ("new a<T>?.b;", "a", 8),
        // tsc names the callee's own text, without the comment before its type arguments.
        ("new a /*c*/ <T>?.b;", "a", 15),
        ("new (a /*c*/) /*d*/ <T>?.b;", "(a /*c*/)", 23),
    ] {
        let message = format!(
            "Invalid optional chain from new expression. Did you mean to call '{callee}()'?"
        );
        assert_eq!(thrown(text), Some((message, at)), "{text:?}");
    }
}

#[test]
fn an_error_typescript_eslint_lets_through_has_no_message() {
    assert_eq!(thrown("import(...a);"), None);
}

/// What typescript-eslint throws for `text`, from all of oxc's errors, and at which byte.
fn thrown_of_all(text: &str) -> Option<(String, u32)> {
    let allocator = oxc_allocator::Allocator::default();
    let errors: Vec<_> = oxc_parser::Parser::new(&allocator, text, SourceType::ts())
        .parse()
        .diagnostics
        .into_iter()
        .map(|error| crate::syntax_error([error], text, &[], 0, 0))
        .collect();
    let error = super::typescript_eslint_error(&errors)?;
    let message = error.typescript_eslint_message()?.into_owned();
    Some((message, error.diagnostic.span.start_offset))
}

#[test]
fn tsc_s_parser_error_wins_over_a_check_oxc_reported_first() {
    let text = "interface I { public a: string } const q = f(1 2);";
    assert_eq!(
        thrown_of_all(text),
        Some(("',' expected.".to_owned(), text.find("2)").unwrap() as u32))
    );
}

#[test]
fn a_check_typescript_eslint_makes_is_thrown_when_tsc_s_parser_finds_nothing() {
    assert_eq!(
        thrown_of_all("interface I { public a: string }"),
        Some((
            "'public' modifier cannot appear on a type member".to_owned(),
            14
        ))
    );
}

#[test]
fn a_checker_error_is_left_unchecked_for_typescript_eslint() {
    let text = "class C { static private a = 1; set x(a, b) {} }";
    let parsed = Tree::build(text, |builder| {
        builder.leave_unchecked(&crate::TYPESCRIPT_ESLINT_UNCHECKED);
        let range = Span::new(0, text.len() as u32);
        builder.program(range, SourceType::ts()).map_err(Into::into)
    });
    parsed.expect("typescript-eslint parses it");
}

#[test]
fn an_abstract_field_with_an_initializer_is_thrown_at_the_initializer() {
    // What typescript-eslint 8.72.1 throws, which checks this itself.
    for (text, at) in [
        ("class K {\n\tabstract a = 1;\n}", 24),
        ("abstract class K { abstract a: number = f(); }", 40),
    ] {
        assert_eq!(
            thrown(text),
            Some((
                "Abstract property cannot have an initializer.".to_owned(),
                at
            )),
            "{text:?}"
        );
    }
}

#[test]
fn a_character_no_token_starts_is_thrown_where_it_is() {
    // What typescript-eslint 8.72.1 throws.
    for (text, at) in [
        ("const 💡 = 1;", 6),
        ("\nconst 💡name = 1;", 7),
        ("a\u{1}b;", 1),
        ("class A { # x }", 10),
    ] {
        assert_eq!(
            thrown(text),
            Some(("Invalid character.".to_owned(), at)),
            "{text:?}"
        );
    }
}

#[test]
fn an_unclosed_jsx_tag_names_its_opening_tag() {
    let jsx = SourceType::ts().with_jsx(true);
    assert_eq!(
        thrown_as("let v = <number>1;", jsx),
        Some((
            "JSX element 'number' has no corresponding closing tag.".to_owned(),
            9
        ))
    );
    assert_eq!(
        thrown_as("let v = <>1;", jsx),
        Some((
            "JSX fragment has no corresponding closing tag.".to_owned(),
            8
        ))
    );
}

#[test]
fn a_string_a_template_or_a_comment_left_open_is_thrown_where_it_stops() {
    // What typescript-eslint 8.73.0 throws: at the line break that ends a string, or at the end.
    for (text, message, at) in [
        ("let y = \"a;", "Unterminated string literal.", 11),
        ("let y = 'a\nlet z;", "Unterminated string literal.", 10),
        ("let y = \"a\r\nlet z;", "Unterminated string literal.", 10),
        // A string holds U+2028, as JavaScript allows.
        (
            "let y = \"a\u{2028}let z;",
            "Unterminated string literal.",
            19,
        ),
        ("let y = `a\nlet z;", "Unterminated template literal.", 17),
        ("let y = `a\n", "Unterminated template literal.", 11),
        ("let y = \"a\u{2029}", "Unterminated string literal.", 13),
        ("let y = 1; /* a\r\n", "'*/' expected.", 17),
        // A `\` before the line break continues the string.
        ("let y = \"a\\\n", "Unterminated string literal.", 12),
        ("let y = \"a\\\r\n", "Unterminated string literal.", 13),
        ("let y = \"a\\\\\n", "Unterminated string literal.", 12),
        ("let y = 1; /* a", "'*/' expected.", 15),
    ] {
        assert_eq!(thrown(text), Some((message.to_owned(), at)), "{text:?}");
    }
}

#[test]
fn an_instantiation_expression_before_a_property_access_is_thrown_at_its_type_arguments() {
    // What typescript-eslint 8.73.0 throws, where tsc's parser reports it.
    let message = "An instantiation expression cannot be followed by a property access.";
    for (text, at) in [
        ("a<number>.c;", 1),
        ("a<number>?.c;", 1),
        ("a.b<number>.c;", 3),
        ("a?.b<number>.c`d`;", 4),
        ("new a<number>.c;", 5),
        ("a<number>\n.c();", 1),
        ("a<b<number>.c>.d;", 3),
        ("f<typeof a<number>.c>();", 10),
        ("a<number>.c;\nimport();", 1),
        // Without a tree too, the `<` that the `>` before the `.` closes.
        ("a /*<*/ <number>.c;\nimport();", 8),
        ("f(\"<\")<number>.c;\nimport();", 6),
        ("f(x<y)<number>.c;\nimport();", 6),
        ("f<A>(x)<B>.c;\nimport();", 7),
        ("f(1 << 2)<number>.c;\nimport();", 9),
        ("f(<T,>(x: T) => x)<number>.c;\nimport();", 18),
        ("a<Map<string, Array<() => number>>>.c;\nimport();", 1),
    ] {
        assert_eq!(thrown(text), Some((message.to_owned(), at)), "{text:?}");
    }
}

#[test]
fn an_escape_short_of_hexadecimal_digits_is_thrown_before_the_string_left_open() {
    // What typescript-eslint 8.73.0 throws: tsc reports the escape as it reads it, after the
    // digits there are, and the string only where it stops.
    for (text, at) in [
        ("let y = \"\\x\nlet z;", 11),
        ("let y = \"\\x4\nlet z;", 12),
        ("let y = \"\\u12\";", 13),
        ("let y = '\\xg';", 11),
    ] {
        let allocator = oxc_allocator::Allocator::default();
        let errors: Vec<_> = oxc_parser::Parser::new(&allocator, text, SourceType::ts())
            .parse()
            .diagnostics
            .into_iter()
            .map(|error| crate::syntax_error([error], text, &[], 0, 0))
            .collect();
        let error = super::typescript_eslint_error(&errors).expect(text);
        let message = error.typescript_eslint_message().map(Cow::into_owned);
        let thrown = message.map(|message| (message, error.typescript_eslint_offset()));
        let expected = ("Hexadecimal digit expected.".to_owned(), at);
        assert_eq!(thrown, Some(expected), "{text:?}");
    }
}
