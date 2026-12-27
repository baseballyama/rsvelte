use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

#[test]
fn each_exported_name_is_found_but_the_default() {
    let source = "export const a = 1, { b, c: [d] } = x; export function e() {} export class F {}\n\
                  const g = 1; export { g, g as h, g as 'i-j', g as default };\n\
                  export { k, default as l } from 'm'; export * as n from 'm'; export * from 'm';\n\
                  export default 1;";
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, SourceType::mjs())
        .parse()
        .program;
    assert_eq!(
        super::exports(&program),
        ["a", "b", "d", "e", "F", "g", "h", "i-j", "k", "l", "n"]
    );
}
