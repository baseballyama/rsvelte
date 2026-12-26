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
      MediaQuery 87..88 "x"
        Identifier 87..88 "x"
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

/// The queries of `@media`, with their conditions and features.
#[test]
fn reads_media_queries_as_the_language_service() {
    let sheet = "@media (max-width: 768px) {} @media screen and (min-width: 1px), print {} \
                 @media not (hover: none) and ((a) or (b)) {} @media (400px <= width < 700px) {} \
                 @media (16/9) {}";
    let expected = r#"Stylesheet 0..170 "…"
  Media 0..28 "@media (max-width: 768px) {}"
    Node 7..25 "(max-width: 768px)"
      MediaQuery 7..25 "(max-width: 768px)"
        MediaCondition 7..25 "(max-width: 768px)"
          MediaFeature 8..24 "max-width: 768px"
            Identifier 8..17 "max-width"
            Numeric 19..24 "768px"
    Declarations 26..28 "{}"
  Media 29..73 "…"
    Node 36..70 "screen and (min-width: 1px), print"
      MediaQuery 36..63 "screen and (min-width: 1px)"
        Identifier 36..42 "screen"
        MediaCondition 47..63 "(min-width: 1px)"
          MediaFeature 48..62 "min-width: 1px"
            Identifier 48..57 "min-width"
            Numeric 59..62 "1px"
      MediaQuery 65..70 "print"
        Identifier 65..70 "print"
    Declarations 71..73 "{}"
  Media 74..118 "…"
    Node 81..115 "not (hover: none) and ((a) or (b))"
      MediaQuery 81..115 "not (hover: none) and ((a) or (b))"
        MediaCondition 81..115 "not (hover: none) and ((a) or (b))"
          MediaFeature 86..97 "hover: none"
            Identifier 86..91 "hover"
            Identifier 93..97 "none"
          MediaCondition 104..114 "(a) or (b)"
            MediaFeature 105..106 "a"
              Identifier 105..106 "a"
            MediaFeature 112..113 "b"
              Identifier 112..113 "b"
    Declarations 116..118 "{}"
  Media 119..153 "@media (400px <= width < 700px) {}"
    Node 126..150 "(400px <= width < 700px)"
      MediaQuery 126..150 "(400px <= width < 700px)"
        MediaCondition 126..150 "(400px <= width < 700px)"
          MediaFeature 127..149 "400px <= width < 700px"
            Numeric 127..132 "400px"
            Identifier 136..141 "width"
            Numeric 144..149 "700px"
    Declarations 151..153 "{}"
  Media 154..170 "@media (16/9) {}"
    Node 161..167 "(16/9)"
      MediaQuery 161..167 "(16/9)"
        MediaCondition 161..167 "(16/9)"
          MediaFeature 162..166 "16/9"
            RatioValue 162..166 "16/9"
    Declarations 168..170 "{}"
"#;
    assert_eq!(dumped(sheet), expected);
}

/// An attribute selector's name and value, and a pseudo-class's arguments the compiler reads no
/// selectors in.
#[test]
fn reads_attributes_and_pseudo_class_arguments_as_the_language_service() {
    let sheet = ":nth-child(1) {} [d|=e i] {} :lang(en) {}";
    let expected = r#"Stylesheet 0..41 "…"
  RuleSet 0..16 ":nth-child(1) {}"
    List 0..13 ":nth-child(1)"
      Selector 0..13 ":nth-child(1)"
        SimpleSelector 0..13 ":nth-child(1)"
          Pseudo 0..13 ":nth-child(1)"
            Identifier 1..10 "nth-child"
            Term 11..12 "1"
              Numeric 11..12 "1"
    Declarations 14..16 "{}"
  RuleSet 17..28 "[d|=e i] {}"
    List 17..25 "[d|=e i]"
      Selector 17..25 "[d|=e i]"
        SimpleSelector 17..25 "[d|=e i]"
          Attribute 17..25 "[d|=e i]"
            Identifier 18..19 "d"
            Operator 19..21 "|="
            BinaryExpression 21..22 "e"
              Term 21..22 "e"
                Identifier 21..22 "e"
    Declarations 26..28 "{}"
  RuleSet 29..41 ":lang(en) {}"
    List 29..38 ":lang(en)"
      Selector 29..38 ":lang(en)"
        SimpleSelector 29..38 ":lang(en)"
          Pseudo 29..38 ":lang(en)"
            Identifier 30..34 "lang"
            SelectorList 35..37 "en"
              Selector 35..37 "en"
                SimpleSelector 35..37 "en"
                  ElementName 35..37 "en"
                    Identifier 35..37 "en"
    Declarations 39..41 "{}"
"#;
    assert_eq!(dumped(sheet), expected);
}

/// A container's name and its queries, with a style query's declaration.
#[test]
fn reads_container_queries_as_the_language_service() {
    let sheet = concat!(
        "@container card (min-width: 410px) and style(color: b) {} ",
        "@container (width < 400px) {}",
    );
    let expected = r#"Stylesheet 0..87 "…"
  AtRule(Container) 0..57 "…"
    Identifier 11..15 "card"
    Node 16..54 "(min-width: 410px) and style(color: b)"
      Node 16..34 "(min-width: 410px)"
        MediaFeature 17..33 "min-width: 410px"
          Identifier 17..26 "min-width"
          Numeric 28..33 "410px"
      Node 39..54 "style(color: b)"
        Node 45..53 "color: b"
          Declaration 45..53 "color: b"
            Property 45..50 "color"
              Identifier 45..50 "color"
            Expression 52..53 "b"
              BinaryExpression 52..53 "b"
                Term 52..53 "b"
                  Identifier 52..53 "b"
    Declarations 55..57 "{}"
  AtRule(Container) 58..87 "@container (width < 400px) {}"
    Node 69..84 "(width < 400px)"
      Node 69..84 "(width < 400px)"
        MediaFeature 70..83 "width < 400px"
          Identifier 70..75 "width"
          Numeric 78..83 "400px"
    Declarations 85..87 "{}"
"#;
    assert_eq!(dumped(sheet), expected);
}

/// A custom property's value in a condition is an expression, and `style` alone names a container.
#[test]
fn reads_custom_properties_in_conditions_as_the_language_service() {
    let sheet = "@supports (--a: b) {} @container style(--c: d) {}";
    let expected = r#"Stylesheet 0..49 "…"
  Supports 0..21 "@supports (--a: b) {}"
    SupportsCondition 10..18 "(--a: b)"
      SupportsCondition 10..18 "(--a: b)"
        CustomPropertyDeclaration 11..17 "--a: b"
          Property 11..14 "--a"
            Identifier 11..14 "--a"
          Expression 16..17 "b"
            BinaryExpression 16..17 "b"
              Term 16..17 "b"
                Identifier 16..17 "b"
    Declarations 19..21 "{}"
  AtRule(Container) 22..49 "@container style(--c: d) {}"
    Identifier 33..38 "style"
    Node 38..46 "(--c: d)"
      Node 38..46 "(--c: d)"
        MediaFeature 39..45 "--c: d"
          Identifier 39..42 "--c"
          Identifier 44..45 "d"
    Declarations 47..49 "{}"
"#;
    assert_eq!(dumped(sheet), expected);
}

/// A namespace's prefix in `@namespace` and before an element name.
#[test]
fn reads_namespaces_as_the_language_service() {
    let sheet = "@namespace svg url(x); svg|circle {} *|a {}";
    let expected = r#"Stylesheet 0..43 "…"
  AtRule(Namespace) 0..22 "@namespace svg url(x);"
    Identifier 11..14 "svg"
    Uri 15..21 "url(x)"
      Node 19..20 "x"
  RuleSet 23..36 "svg|circle {}"
    List 23..33 "svg|circle"
      Selector 23..33 "svg|circle"
        SimpleSelector 23..33 "svg|circle"
          ElementName 23..33 "svg|circle"
            NamespacePrefix 23..27 "svg|"
              Identifier 23..26 "svg"
            Identifier 27..33 "circle"
    Declarations 34..36 "{}"
  RuleSet 37..43 "*|a {}"
    List 37..40 "*|a"
      Selector 37..40 "*|a"
        SimpleSelector 37..40 "*|a"
          ElementName 37..40 "*|a"
            NamespacePrefix 37..39 "*|"
            Identifier 39..40 "a"
    Declarations 41..43 "{}"
"#;
    assert_eq!(dumped(sheet), expected);
}
