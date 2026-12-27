//! How the emit prints numbers, strings, templates and optional chains: as TypeScript's emit
//! prints them.

use oxc_allocator::Allocator;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::SourceType;
use rsvelte_typescript_compile::emit;

/// What the emit starts a declaration's file with: a file without an export is not a module.
fn prologue(declaration: &str) -> &'static str {
    if declaration.starts_with("export") {
        ""
    } else {
        "\"use strict\";\n"
    }
}

#[test]
fn numbers_print_as_typescripts_emit_prints_them() {
    // TypeScript 6.0.3's `transpileModule`: `canUseOriginalText`'s cases, in a module and a script.
    let kept =
        "0x10, 0X1F, 0B11, 0O17, 1e3, 1E3, 1.50, .5, 5., 0, 1_000, 0b1_1, 0o1_7, 0x1_0, 1_0.5";
    for (written, printed) in [
        ("010, 0777", "8, 511"),
        ("08, 09.5, 08e1, 00", "8, 9.5, 80, 0"),
        (
            "10n, 1_0n, 0b11n, 0o7n, 0x1fn, 0X1_Fn",
            "10n, 10n, 3n, 7n, 0x1fn, 0x1fn",
        ),
        (kept, kept),
    ] {
        for declaration in ["export const x", "const x"] {
            let allocator = Allocator::default();
            let source_text = format!("{declaration} = [{written}];\n");
            let parsed = Parser::new(&allocator, &source_text, SourceType::ts()).parse();
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let words = |text: &str| text.split_whitespace().collect::<String>();
            let expected = words(&format!(
                "{}{declaration} = [{printed}];",
                prologue(declaration)
            ));
            assert_eq!(words(&emit(&parsed.program)), expected, "{source_text}");
        }
    }
}

#[test]
fn a_string_statement_and_a_tagged_template_print_as_typescripts_emit_prints_them() {
    // TypeScript 6.0.3's `transpileModule`: a string statement as written, a literal operand bare
    // and a space before a tagged template's template.
    for (written, printed) in [
        (
            "export const a = 1;\n\"use strict\";\n",
            "export const a = 1;\n\"use strict\";\n",
        ),
        (
            "export const a = 1;\n\"x\";\n",
            "export const a = 1;\n\"x\";\n",
        ),
        ("type T = 1;\n\"x\";\nexport {};\n", "\"x\";\nexport {};\n"),
        ("(\"x\");\nexport {};\n", "(\"x\");\nexport {};\n"),
        (
            "export const a = \"a\".length;\n",
            "export const a = \"a\".length;\n",
        ),
        ("export const a = a`t`;\n", "export const a = a `t`;\n"),
        (
            "export const a = a.b<T>`t${c}`;\n",
            "export const a = a.b `t${c}`;\n",
        ),
        (
            "export const a = 1 .x`t`;\n",
            "export const a = 1..x `t`;\n",
        ),
    ] {
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, written, SourceType::ts()).parse();
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        assert_eq!(emit(&parsed.program), printed, "{written}");
    }
}

#[test]
fn a_number_a_property_access_follows_prints_as_typescripts_emit_prints_it() {
    // TypeScript 6.0.3's `transpileModule`, which writes `mayNeedDotDotForPropertyAccess`'s dot.
    for (written, printed) in [
        ("1 .toString()", "1..toString()"),
        ("1_0 .x", "1_0..x"),
        ("10 .x", "10..x"),
        ("0 .x", "0..x"),
        ("1..toString()", "1..toString()"),
        ("1.0.toString()", "1.0.toString()"),
        ("1.5.x", "1.5.x"),
        (".5.x", ".5.x"),
        ("5..x", "5..x"),
        ("1e3.x", "1e3.x"),
        ("1E3.x", "1E3.x"),
        ("0x10.x", "0x10.x"),
        ("0X10.x", "0X10.x"),
        ("0b1.x", "0b1.x"),
        ("0o7.x", "0o7.x"),
        ("1n.x", "1n.x"),
        ("08 .x", "8..x"),
        ("010 .x", "8..x"),
        ("1 ?.x", "1?.x"),
        ("1 [\"x\"]", "1[\"x\"]"),
        ("1 .x()", "1..x()"),
        ("-1 .x", "-1..x"),
        ("1 .x.y", "1..x.y"),
    ] {
        for declaration in ["export const a", "const a"] {
            let allocator = Allocator::default();
            let source_text = format!("{declaration} = {written};\n");
            let parsed = Parser::new(&allocator, &source_text, SourceType::ts()).parse();
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let expected = format!("{}{declaration} = {printed};\n", prologue(declaration));
            assert_eq!(emit(&parsed.program), expected, "{source_text}");
        }
    }
}

#[test]
fn a_number_before_a_private_field_gets_the_same_dot_as_a_public_property() {
    // TypeScript 6.0.3's `transpileModule`.
    for (written, printed) in [
        ("(1 as any).#p", "1..#p"),
        ("1 .#p", "1..#p"),
        ("1.5.#p", "1.5.#p"),
        ("0x1.#p", "0x1.#p"),
        ("(1).#p", "(1).#p"),
        ("(1 as any).#p?.x", "1..#p?.x"),
    ] {
        let allocator = Allocator::default();
        let source_text = format!("export class C {{ #p; a = {written}; }}");
        let parsed = Parser::new(&allocator, &source_text, SourceType::ts()).parse();
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let output = emit(&parsed.program);
        assert!(
            output.contains(&format!("a = {printed};")),
            "{written}: {output}"
        );
    }
}

#[test]
fn a_number_whose_dropped_parentheses_come_before_a_property_access_gets_its_dot() {
    // TypeScript 6.0.3's `transpileModule`.
    for (written, printed) in [
        ("(1 as any).x", "1..x"),
        ("(1 as any).toString()", "1..toString()"),
        ("((1 as any)).x", "1..x"),
        ("(<any>1).x", "1..x"),
        ("(1 satisfies any).x", "1..x"),
        ("1!.x", "1..x"),
        ("(1 as any)!.x", "1..x"),
        ("((1 as any)! as any).x", "1..x"),
        ("(1 as any as b).x", "1..x"),
        ("(1 as any.b).x", "1..x"),
        ("(1 as /*c*/ any).x", "1..x"),
        ("(1 as any\n).x", "1..x"),
        ("((1 as any)\n).x", "1..x"),
        ("(1_0 as any).x", "1_0..x"),
        ("(1.5 as any).x", "1.5.x"),
        ("(0x1 as any).x", "0x1.x"),
        ("(1 as any)?.x", "1?.x"),
        ("(1).x", "(1).x"),
        ("((1) as any).x", "(1).x"),
        ("(<any>(1)).x", "(1).x"),
        ("(1!).x", "(1).x"),
        ("((1 as any)!).x", "(1).x"),
    ] {
        assert_eq!(emitted(written), printed, "{written}");
    }
    // TypeScript writes a comment or a line break before the dot of each, and no second dot.
    for written in [
        "(1 as any /*c*/).x",
        "(1 /*c*/ as any).x",
        "(1 as any) /*c*/.x",
        "(1 as any)\n.x",
        "(1 as any\n/*c*/).x",
        "((1 as any) /*c*/).x",
        "(1 /*c*/! as any).x",
        "(1 as any)!\n.x",
    ] {
        assert!(!emitted(written).contains(".."), "{written}");
    }
}

#[test]
fn an_optional_chain_whose_dropped_parentheses_come_before_an_optional_link_joins_it() {
    // TypeScript 6.0.3's `transpileModule`.
    for (written, printed) in [
        ("(x?.y as any)?.()", "x?.y?.()"),
        ("(x?.y as any)?.z", "x?.y?.z"),
        ("(x?.y as any)?.[z]", "x?.y?.[z]"),
        ("(x?.y as any)?.z.w", "x?.y?.z.w"),
        ("(x?.() as any)?.()", "x?.()?.()"),
        ("(<any>x?.y)?.()", "x?.y?.()"),
        ("(x?.y as any)!?.()", "x?.y?.()"),
        ("((x?.y as any)?.z as any)?.w", "x?.y?.z?.w"),
        ("((x?.y as any).z as any)?.w", "(x?.y).z?.w"),
        ("(a?.b as any)?.c(d?.e)", "a?.b?.c(d?.e)"),
        ("delete (x?.y as any)?.z", "delete x?.y?.z"),
        ("(x?.y as any)?.<T>()", "x?.y?.()"),
        ("(x?.y as any).z", "(x?.y).z"),
        ("(x?.y as any)[z]", "(x?.y)[z]"),
        ("(x?.y as any)()", "(x?.y)()"),
        ("new (x?.y as any)()", "new (x?.y)()"),
        ("((x?.y) as any)?.()", "(x?.y)?.()"),
        ("(x?.y)?.()", "(x?.y)?.()"),
        ("(x?.y!)?.()", "(x?.y)?.()"),
        ("((x?.y as any)!)?.()", "(x?.y)?.()"),
        ("(x?.y<T> as any)?.z", "(x?.y)?.z"),
        ("(x?.y<T> as any)?.()", "(x?.y)?.()"),
        ("(x?.y<T> satisfies any)?.[z]", "(x?.y)?.[z]"),
        ("(<any>x?.y<T>)?.z", "(x?.y)?.z"),
        ("(x?.()<T> as any)?.z", "(x?.())?.z"),
        ("((x?.y as any)<T> as any)?.z", "(x?.y)?.z"),
    ] {
        assert_eq!(emitted(written), printed, "{written}");
    }
}

/// What the emit writes the expression `written` as.
fn emitted(written: &str) -> String {
    let allocator = Allocator::default();
    let source_text = format!("export const a = {written};\n");
    let parsed = Parser::new(&allocator, &source_text, SourceType::ts()).parse();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let text = emit(&parsed.program);
    let expression = text
        .strip_prefix("export const a = ")
        .expect("the declaration");
    expression.trim_end().trim_end_matches(';').to_owned()
}

/// A source written around a number.
type Shape = fn(&str) -> String;

#[test]
fn a_number_in_parentheses_or_before_a_comment_or_a_line_break_gets_no_second_dot() {
    // TypeScript 6.0.3's `transpileModule`: `shouldEmitDotDot` writes the second dot after each
    // of these numbers only where nothing but white space that is not a line break comes before
    // the dot.
    let numbers = [
        "1",
        "0",
        "9007199254740993",
        "1_000",
        "010",
        "08",
        "100000000000000000000",
    ];
    let shapes: [(Shape, bool); 17] = [
        (|n| format!("({n}).x"), false),
        (|n| format!("({n} ).x"), false),
        (|n| format!("{n}\n.x"), false),
        (|n| format!("{n}\r.x"), false),
        (|n| format!("{n}\r\n.x"), false),
        (|n| format!("{n}\u{2028}.x"), false),
        (|n| format!("{n}\u{2029}.x"), false),
        (|n| format!("{n} /*c*/ .x"), false),
        (|n| format!("{n} // c\n.x"), false),
        (|n| format!("{n}\t.x"), true),
        (|n| format!("{n}\u{b}.x"), true),
        (|n| format!("{n}\u{c}.x"), true),
        (|n| format!("{n}\u{a0}.x"), true),
        (|n| format!("{n}\u{feff}.x"), true),
        (|n| format!("{n}\u{3000}.x"), true),
        (|n| format!("{n}\u{85}.x"), true),
        (|n| format!("{n}\u{200b}.x"), true),
    ];
    for number in numbers {
        for (shape, dotted) in shapes {
            for declaration in ["export const a", "const a"] {
                let allocator = Allocator::default();
                let source_text = format!("{declaration} = {};\n", shape(number));
                // As the tree reads a script, which leaves U+0085 and U+200B to its host.
                let options = ParseOptions {
                    whitespace_beyond_ecmascript: true,
                    ..ParseOptions::default()
                };
                let parsed = Parser::new(&allocator, &source_text, SourceType::ts())
                    .with_options(options)
                    .parse();
                assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
                let emitted = emit(&parsed.program);
                assert_eq!(
                    emitted.contains(".."),
                    dotted,
                    "{source_text:?} {emitted:?}"
                );
            }
        }
    }
}
