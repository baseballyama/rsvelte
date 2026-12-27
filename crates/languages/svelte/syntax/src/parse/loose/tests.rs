use oxc_span::GetSpan;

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

/// The kinds and texts of the tokens an editor's parse reads of `text`.
fn read_for_editor(text: &str) -> Vec<(crate::syntax_tree::TokenType, &str)> {
    let component = crate::parse::parse_for_editor(text).expect("an editor's parse reads it");
    assert_eq!(component.tokens.check_lossless(text), Ok(()));
    (component.tokens.iter())
        .map(|token| (token.kind, token.span.text(text)))
        .collect()
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the texts are blocks of a component"
)]
fn an_editors_parse_reads_past_a_tag_whose_word_is_typed() {
    use crate::syntax_tree::TokenType::{BlockOpen, MustacheClose, MustacheOpen, Whitespace};
    assert_eq!(read_for_editor("{#"), [(BlockOpen, "{#")]);
    assert_eq!(
        read_for_editor("{ @ht }"),
        [
            (MustacheOpen, "{"),
            (Whitespace, " "),
            (BlockOpen, "@ht"),
            (Whitespace, " "),
            (MustacheClose, "}"),
        ]
    );
    for text in [
        "{#", "{#e}", "{#if}", "{@", "{/if}", "{:else}", "<p {@}>", "<!--",
    ] {
        crate::parse::parse_loose(text).unwrap_err();
        read_for_editor(text);
    }
}

#[test]
fn the_block_around_a_tag_whose_word_is_typed_still_closes() {
    for text in [
        "{#if a}{:}{/if}",
        "{#each a as b}{/e}{/each}",
        "{#if a}<p>{/}</p>{/if}",
        "{#await a}{#}{/await}",
    ] {
        let component = crate::parse::parse_for_editor(text).expect("an editor's parse reads it");
        let [only] = component.children(component.root) else {
            panic!("one block is at the root of {text}");
        };
        assert_eq!(component.node(*only).span().text(text), text);
        assert!(component.left_open.is_empty(), "{text}");
    }
}

#[test]
fn an_editors_expression_before_a_keyword_ends_where_it_starts_or_later() {
    for text in [
        "{#each as x}{/each}",
        "{#each  as x}{/each}",
        "{#await then x}{/await}",
    ] {
        let component = crate::parse::parse_for_editor(text).expect("an editor's parse reads it");
        let [only] = component.children(component.root) else {
            panic!("one block is at the root of {text}");
        };
        let (crate::syntax_tree::TemplateNode::Each { expression, .. }
        | crate::syntax_tree::TemplateNode::Await { expression, .. }) = component.node(*only)
        else {
            panic!("a block is at the root of {text}");
        };
        let span = component.javascript.get_expression(*expression).span();
        assert!(span.start <= span.end, "{text}: {span:?}");
    }
}

#[test]
fn an_editors_parse_reads_a_render_tag_before_its_call_is_typed() {
    for text in ["{@render }", "{@render row}", "{@render rows.}"] {
        crate::parse::parse_loose(text).unwrap_err();
        crate::parse::parse_for_editor(text).expect("an editor's parse reads it");
    }
}
