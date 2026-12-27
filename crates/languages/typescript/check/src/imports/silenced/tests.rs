use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

/// Each script, and what silences its last import, as TypeScript 7.1.2 finds it.
#[test]
fn a_directive_silences_the_next_line_of_code() {
    let import = "import a from 'a';";
    let cells = [
        ("// @ts-ignore\n", Some("// @ts-ignore")),
        ("// @ts-expect-error why\n", Some("// @ts-expect-error why")),
        ("/* @ts-ignore */\n", Some("/* @ts-ignore */")),
        ("/**\n * @ts-ignore */\n", Some(" * @ts-ignore */")),
        ("// @ts-ignore\n\n// why\n", Some("// @ts-ignore")),
        ("// @ts-ignore\r\n", Some("// @ts-ignore")),
        ("let b; // @ts-ignore\n", Some("// @ts-ignore")),
        ("// @ts-ignore\nlet b;\n", None),
        ("/* @ts-ignore\n */\n", None),
        ("// see @ts-ignore\n", None),
        ("let b = '// @ts-ignore';\n", None),
        ("", None),
    ];
    for (before, expected) in cells {
        let source = format!("{before}{import}");
        let allocator = Allocator::default();
        let program = Parser::new(&allocator, &source, SourceType::ts())
            .parse()
            .program;
        let found = crate::imports(&program, &source);
        let silenced = found.last().and_then(|import| import.silenced);
        assert_eq!(
            silenced.map(|span| span.text(&source)),
            expected,
            "{before:?}"
        );
    }
}
