use std::fmt::Write as _;

use super::*;

/// The nodes of the style sheet `sheet`, a line each, indented by depth, with their spans in it.
fn dumped(sheet: &str) -> String {
    let text = format!("<style>{sheet}</style>");
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let sheet = crate::stylesheet::of(&component, &text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    let nodes = Nodes::new(sheet, &text);
    let mut out = String::new();
    let mut stack = vec![(ROOT, 0)];
    while let Some((id, depth)) = stack.pop() {
        let node = nodes.get(id);
        let span = node.span.map_or_else(
            || "-".to_owned(),
            |s| {
                // A long node is no easier to check by its text.
                let shown = s.text(&text);
                let shown = if shown.len() > 40 { "…" } else { shown };
                format!("{}..{} {shown:?}", s.start_offset - 7, s.end_offset - 7)
            },
        );
        let kind = match node.kind {
            Kind::Declaration { custom: true, .. } => "CustomPropertyDeclaration".to_owned(),
            Kind::Declaration { .. } => "Declaration".to_owned(),
            kind => format!("{kind:?}"),
        };
        _ = writeln!(out, "{}{kind} {span}", "  ".repeat(depth));
        stack.extend(node.children.iter().rev().map(|&child| (child, depth + 1)));
    }
    out
}

/// The nodes `vscode-css-languageservice` 6.3.10 builds, with its names for them.
#[test]
fn builds_the_language_services_nodes() {
    let sheet = "a.b:hover > c, d { color: red !important; --x: 1px; e { f: rgb(1, 2) url(x) } } \
               @media x { g {} }";
    let expected = r#"Stylesheet 0..97 "…"
  RuleSet 0..79 "…"
    List 0..16 "a.b:hover > c, d"
      Selector 0..13 "a.b:hover > c"
        SimpleSelector 0..9 "a.b:hover"
          ElementName 0..1 "a"
            Identifier 0..1 "a"
          Class 1..3 ".b"
            Identifier 2..3 "b"
          Pseudo 3..9 ":hover"
            Identifier 4..9 "hover"
        Combinator 10..11 ">"
        SimpleSelector 12..13 "c"
          ElementName 12..13 "c"
            Identifier 12..13 "c"
      Selector 15..16 "d"
        SimpleSelector 15..16 "d"
          ElementName 15..16 "d"
            Identifier 15..16 "d"
    Declarations 17..79 "…"
      Declaration 19..40 "color: red !important"
        Property 19..24 "color"
          Identifier 19..24 "color"
        Expression 26..29 "red"
          BinaryExpression 26..29 "red"
            Term 26..29 "red"
              Identifier 26..29 "red"
        Prio 30..40 "!important"
      CustomPropertyDeclaration 42..50 "--x: 1px"
        Property 42..45 "--x"
          Identifier 42..45 "--x"
        Expression 47..50 "1px"
          BinaryExpression 47..50 "1px"
            Term 47..50 "1px"
              Numeric 47..50 "1px"
      RuleSet 52..77 "e { f: rgb(1, 2) url(x) }"
        List 52..53 "e"
          Selector 52..53 "e"
            SimpleSelector 52..53 "e"
              ElementName 52..53 "e"
                Identifier 52..53 "e"
        Declarations 54..77 "{ f: rgb(1, 2) url(x) }"
          Declaration 56..75 "f: rgb(1, 2) url(x)"
            Property 56..57 "f"
              Identifier 56..57 "f"
            Expression 59..75 "rgb(1, 2) url(x)"
              BinaryExpression 59..68 "rgb(1, 2)"
                Term 59..68 "rgb(1, 2)"
                  Function 59..68 "rgb(1, 2)"
                    Identifier 59..62 "rgb"
                    List 63..67 "1, 2"
                      FunctionArgument 63..64 "1"
                        Expression 63..64 "1"
                          BinaryExpression 63..64 "1"
                            Term 63..64 "1"
                              Numeric 63..64 "1"
                      FunctionArgument 66..67 "2"
                        Expression 66..67 "2"
                          BinaryExpression 66..67 "2"
                            Term 66..67 "2"
                              Numeric 66..67 "2"
              BinaryExpression 69..75 "url(x)"
                Term 69..75 "url(x)"
                  Uri 69..75 "url(x)"
                    Node 73..74 "x"
  Media 80..97 "@media x { g {} }"
    Node 87..88 "x"
    Declarations 89..97 "{ g {} }"
      RuleSet 91..95 "g {}"
        List 91..92 "g"
          Selector 91..92 "g"
            SimpleSelector 91..92 "g"
              ElementName 91..92 "g"
                Identifier 91..92 "g"
        Declarations 93..95 "{}"
"#;
    assert_eq!(dumped(sheet), expected);
}

/// A condition of `@supports` holds its declarations; one nested in parentheses is left out.
#[test]
fn reads_a_supports_condition_as_the_language_service() {
    let sheet = "@supports (color: rgb(1, 2, 3)) and (display: grid) { } \
                 @supports not ((color: green) or (x: y)) { } \
                 @supports selector(:has(a)) or (color: #fff) { }";
    let expected = r##"Stylesheet 0..149 "…"
  Supports 0..55 "…"
    SupportsCondition 10..51 "…"
      SupportsCondition 10..31 "(color: rgb(1, 2, 3))"
        Declaration 11..30 "color: rgb(1, 2, 3)"
          Property 11..16 "color"
            Identifier 11..16 "color"
          Expression 18..30 "rgb(1, 2, 3)"
            BinaryExpression 18..30 "rgb(1, 2, 3)"
              Term 18..30 "rgb(1, 2, 3)"
                Function 18..30 "rgb(1, 2, 3)"
                  Identifier 18..21 "rgb"
                  List 22..29 "1, 2, 3"
                    FunctionArgument 22..23 "1"
                      Expression 22..23 "1"
                        BinaryExpression 22..23 "1"
                          Term 22..23 "1"
                            Numeric 22..23 "1"
                    FunctionArgument 25..26 "2"
                      Expression 25..26 "2"
                        BinaryExpression 25..26 "2"
                          Term 25..26 "2"
                            Numeric 25..26 "2"
                    FunctionArgument 28..29 "3"
                      Expression 28..29 "3"
                        BinaryExpression 28..29 "3"
                          Term 28..29 "3"
                            Numeric 28..29 "3"
      SupportsCondition 36..51 "(display: grid)"
        Declaration 37..50 "display: grid"
          Property 37..44 "display"
            Identifier 37..44 "display"
          Expression 46..50 "grid"
            BinaryExpression 46..50 "grid"
              Term 46..50 "grid"
                Identifier 46..50 "grid"
    Declarations 52..55 "{ }"
  Supports 56..100 "…"
    SupportsCondition 66..96 "not ((color: green) or (x: y))"
      SupportsCondition 70..96 "((color: green) or (x: y))"
    Declarations 97..100 "{ }"
  Supports 101..149 "…"
    SupportsCondition 111..145 "selector(:has(a)) or (color: #fff)"
      SupportsCondition 111..128 "selector(:has(a))"
      SupportsCondition 132..145 "(color: #fff)"
        Declaration 133..144 "color: #fff"
          Property 133..138 "color"
            Identifier 133..138 "color"
          Expression 140..144 "#fff"
            BinaryExpression 140..144 "#fff"
              Term 140..144 "#fff"
                HexColor 140..144 "#fff"
    Declarations 146..149 "{ }"
"##;
    assert_eq!(dumped(sheet), expected);
}
