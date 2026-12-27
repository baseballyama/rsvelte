use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

#[test]
fn a_require_imports_a_module_in_the_language_that_reads_it_so() {
    let source =
        "import A = require('one'); const b = require('two'); require(b); c.require('no');";
    let imports = |source: &str, source_type| {
        let allocator = Allocator::default();
        let program = Parser::new(&allocator, source, source_type).parse().program;
        (super::imports(&program, source).into_iter())
            .map(|import| (import.specifier, import.names))
            .collect::<Vec<_>>()
    };
    let one = ("one".to_owned(), vec!["A".to_owned()]);
    assert_eq!(imports(source, SourceType::ts()), [one]);
    let script = &source[source.find("const").expect("a statement")..];
    let two = ("two".to_owned(), Vec::new());
    assert_eq!(imports(script, SourceType::mjs()), [two]);
}
