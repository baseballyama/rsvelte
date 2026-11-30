use super::*;

fn syntax_tree(source: &str) -> String {
    parse(source, false).expect("parses")
}

#[test]
fn a_later_script_takes_the_comments_read_before_it() {
    let json = syntax_tree("<script module>/* m */ let x;</script>\n<script>let a;</script>");
    let instance = &json[json.find("\"instance\"").expect("an instance")..];
    assert!(instance.contains("\"leadingComments\":[{\"type\":\"Block\",\"value\":\" m \""));
}

#[test]
fn a_byte_order_mark_moves_no_position() {
    assert_eq!(syntax_tree("\u{feff}<p></p>"), syntax_tree("<p></p>"));
}

#[test]
fn the_loose_parser_reads_a_component_being_typed() {
    let source = "<div>{a.}<span>";
    parse(source, false).unwrap_err();
    let json = parse(source, true).expect("parses loosely");
    // The expression it cannot read has no name and no `loc`.
    assert!(json.contains(r#""expression":{"type":"Identifier","name":"","start":6,"end":8}"#));
    // The innermost open element ends with the component, and the one around it at -1.
    assert!(json.contains(r#""type":"RegularElement","start":0,"end":-1,"#));
    assert!(json.contains(r#""type":"RegularElement","start":9,"end":15,"#));
}

#[test]
fn a_script_attribute_value_without_its_closing_quote_drops_its_last_character() {
    // Upstream's `regex_attribute_value` reads `"ts` as the unquoted text and drops both ends.
    let json = syntax_tree("<script lang=\"ts>x</script>");
    assert!(json.contains(r#""value":[{"start":14,"end":15,"type":"Text","raw":"t","data":"t"}]"#));
    parse("<script lang= \"ts\"></script>", false).expect("whitespace may follow the `=`");
}
