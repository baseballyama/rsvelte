use super::find_matching_bracket;

#[test]
fn the_matching_bracket_is_past_strings_comments_and_regular_expressions() {
    let source = r#"a + "}" + '\'}' + `}` /* } */ + /}/ + {b} }"#;
    assert_eq!(
        find_matching_bracket(source, 0, b'{'),
        Some(source.len() - 1)
    );
}

#[test]
fn only_brackets_of_the_kind_count() {
    assert_eq!(find_matching_bracket("a(b]) )", 0, b'('), Some(6));
    assert_eq!(find_matching_bracket("a.", 0, b'{'), None);
}

#[test]
fn a_quote_closes_on_its_line_or_nothing_matches() {
    assert_eq!(find_matching_bracket("'a\n}", 0, b'{'), None);
    assert_eq!(find_matching_bracket("`a\n}`}", 0, b'{'), Some(5));
}

#[test]
fn the_component_ends_inside_the_open_nodes_innermost_first() {
    use crate::syntax_tree::{ElementEnd, TemplateNode};
    let component = crate::parse::parse_loose("{#if a}<p>").expect("parses loosely");
    let names: Vec<_> = (component.left_open.iter())
        .map(|&node| match component.node(node) {
            TemplateNode::Element { end, .. } => {
                assert_eq!(*end, ElementEnd::LeftOpen);
                "p"
            }
            TemplateNode::If { .. } => "if",
            _ => "other",
        })
        .collect();
    assert_eq!(names, ["p", "if"]);
    crate::parse::parse("{#if a}<p>").unwrap_err();
}
