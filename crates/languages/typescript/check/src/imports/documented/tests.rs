use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

/// Each specifier the imports of `source` name, as the source has it at the import's span, and
/// the names it binds.
fn named(source: &str, source_type: SourceType) -> Vec<(String, Vec<String>)> {
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type).parse().program;
    (crate::imports(&program, source).into_iter())
        .map(|import| {
            let text = import.at.text(source);
            assert_eq!(text[1..text.len() - 1], import.specifier);
            (import.specifier, import.names)
        })
        .collect()
}

#[test]
fn a_type_and_an_import_tag_name_a_module() {
    let source = "/** é @type {import(\"no\").A} */\nlet a;\n\
                  /** @type {{ a: import('one').A, b: typeof import(\"two\") }} */\nlet b;\n\
                  /**\n * Words, import(\"no\").\n \
                  * @param {import(\n *   'three').A} [x] import('no')\n \
                  * @import { m as n } from \"four\"\n * @import * as ns\n\
                   *   from 'five' - words's\n \
                  * @see {import('no').A}\n */\nfunction f(x) {}\n\
                  // @type {import('no').A}\n\
                  /* @type {import('no').A} */\n/** @type {import('no' */\n";
    let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        named(source, SourceType::mjs()),
        [
            ("one".to_owned(), names(&[])),
            ("two".to_owned(), names(&[])),
            ("three".to_owned(), names(&[])),
            ("four".to_owned(), names(&["n"])),
            ("five".to_owned(), names(&["ns"])),
        ]
    );
    assert_eq!(named(source, SourceType::ts()), []);
}
