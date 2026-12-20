use tower_lsp_server::gen_lsp_types::{Position, Range, SymbolKind};

use super::{flatten, nest};

#[test]
fn a_nested_symbol_spans_its_element_and_holds_the_elements_in_it() {
    let text = "<div class=\"a\">\n\t<span>é</span>\n</div>\n";
    let component = rsvelte_svelte_syntax::parse::parse(text).expect("parses");
    let lines = super::super::convert::lines(text);
    let mut flat = Vec::new();
    flatten(
        rsvelte_svelte_editor::symbols::symbols(&component, text),
        &mut flat,
    );
    let nested = nest(&lines, flat);
    let range =
        |a: (u32, u32), b: (u32, u32)| Range::new(Position::new(a.0, a.1), Position::new(b.0, b.1));
    let [div] = nested.as_slice() else {
        panic!("one symbol, not {nested:?}");
    };
    assert_eq!(
        (div.name.as_str(), div.range),
        ("div.a", range((0, 0), (2, 6)))
    );
    assert_eq!(div.selection_range, div.range);
    let [span] = div.children.as_deref().unwrap_or_default() else {
        panic!("one child, not {:?}", div.children);
    };
    // Columns count UTF-16 code units, as the protocol does.
    assert_eq!(
        (span.name.as_str(), span.range),
        ("span", range((1, 1), (1, 15)))
    );
    assert_eq!(span.children, Some(Vec::new()));
}

#[test]
fn a_style_sheet_symbol_nests_in_the_style_element() {
    let text = "<style>\n\t.a {}\n</style>\n";
    let component = rsvelte_svelte_syntax::parse::parse(text).expect("parses");
    let mut flat = Vec::new();
    flatten(
        rsvelte_svelte_editor::symbols::symbols(&component, text),
        &mut flat,
    );
    let sheet = rsvelte_svelte_editor::stylesheet::of(&component, text).expect("reads as CSS");
    flat.extend(rsvelte_svelte_editor::stylesheet::symbols::symbols(
        sheet.expect("has one"),
        text,
    ));
    let nested = nest(&super::super::convert::lines(text), flat);
    let [style] = nested.as_slice() else {
        panic!("one symbol, not {nested:?}");
    };
    let [rule] = style.children.as_deref().unwrap_or_default() else {
        panic!("one child, not {:?}", style.children);
    };
    assert_eq!(
        (style.name.as_str(), style.kind),
        ("style", SymbolKind::Field)
    );
    assert_eq!((rule.name.as_str(), rule.kind), (".a", SymbolKind::Class));
}
