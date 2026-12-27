use super::*;
use crate::stylesheet::completion::completions;

/// What is offered at the `|` of `marked`, a style sheet in `language`: each label with the text it
/// replaces.
fn offered(language: &str, marked: &str) -> Vec<(String, String)> {
    let open = format!("<style lang=\"{language}\">");
    let offset = open.len() + marked.find('|').expect("a cursor");
    let text = format!("{open}{}</style>", marked.replacen('|', "", 1));
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let Some(source) = Source::of(&component, &text) else {
        return Vec::new();
    };
    let settings = Settings::new(source.language);
    let offset = offset as u32;
    let place = completions(source, &text, offset, true, &[]).and_then(|found| found.place);
    (place.into_iter())
        .flat_map(|place| expansions(source, &text, offset, place, &settings))
        .map(|(span, item)| (item.label, span.text(&text).to_owned()))
        .collect()
}

/// Style sheets being typed, with what svelte-language-server 0.19.2 offers in each.
const CASES: &[(&str, &str, &[&str])] = &[
    ("", "p { m10| }", &["margin: 10px;"]),
    ("", "p {\n\tm10|\n}", &["margin: 10px;"]),
    ("", "p {\n\tcolor: red;\n\tm10|\n}", &["margin: 10px;"]),
    ("", "p {\n\tm10|\n\tcolor: red;\n}", &["margin: 10px;"]),
    ("", "p { color: #f| }", &["#fff"]),
    ("", "p { margin:a| }", &[]),
    ("", "m10|", &[]),
    ("", "m10| { }", &[]),
    ("", "p m10| { }", &[]),
    ("", "@media m10| { }", &[]),
    ("", "@media x { m10| }", &["margin: 10px;"]),
    ("", "@media x { p { m10| } }", &["margin: 10px;"]),
    ("", "p { &:hover { m10| } }", &["margin: 10px;"]),
    ("", "p { .m10| {} }", &[]),
    ("", "p { /* m10| */ }", &["margin: 10px;"]),
    ("", "p { background: url(m10|) }", &[]),
    ("", "p { width: calc(m10|) }", &[]),
    ("", "p { content: \"m10|\" }", &[]),
    ("", "@font-face { m10| }", &["margin: 10px;"]),
    ("", "p { @m| }", &["@media screen {\n\t\n}"]),
    ("", "p { width| }", &[]),
    ("", "p { m10|", &["margin: 10px;"]),
    ("", "p { color: red;m10| }", &["margin: 10px;"]),
    ("", "p { m10+p5| }", &["margin: 10px;\npadding: 5px;"]),
    ("scss", "p { m10| }", &["margin: 10px;"]),
    ("scss", "$x: m10|;", &[]),
    ("scss", "p { $x: 1; m10| }", &["margin: 10px;"]),
    ("scss", "p { @include m10| }", &[]),
    ("scss", "@mixin a { m10| }", &["margin: 10px;"]),
    ("scss", "p { .a { m10| } }", &["margin: 10px;"]),
    ("scss", "p { #{m10|} }", &[]),
    ("scss", "p { @extend .m10| }", &[]),
    ("scss", "p { // m10|\n }", &["margin: 10px;"]),
    ("scss", "p { @if $a { m10| } }", &["margin: 10px;"]),
    ("scss", "p { width: #{m10|}; }", &[]),
    ("scss", "@function a() { @return m10| }", &[]),
    ("scss", "m10|", &[]),
    ("less", "p { m10| }", &["margin: 10px;"]),
    ("less", "@x: m10|;", &[]),
    ("less", "p { .m10|; }", &[]),
    ("less", ".a() { m10| }", &["margin: 10px;"]),
    ("less", "p { @x: 1; m10| }", &["margin: 10px;"]),
    ("less", "p { @m10| }", &["@media 10 {\n\t\n}"]),
    ("sass", "p\n\tm10|\n", &["margin: 10px"]),
    ("sass", "m10|", &["margin: 10px"]),
    ("postcss", "p { m10| }", &["margin: 10px;"]),
    ("stylus", "p { m10| }", &[]),
    ("text/scss", "p { m10| }", &["margin: 10px;"]),
    ("foo", "p { m10| }", &["margin: 10px;"]),
];

#[test]
fn abbreviations_are_offered_where_the_official_server_offers_them() {
    for (language, marked, expected) in CASES {
        let labels: Vec<_> = (offered(language, marked).into_iter())
            .map(|(label, _)| label)
            .collect();
        assert_eq!(labels, *expected, "{language} {marked}");
    }
}

#[test]
fn no_property_is_offered_as_a_value() {
    // The official server offers `right: ;` and `margin: 10px;` here.
    assert_eq!(offered("css", "p { color: r| }"), []);
    assert_eq!(offered("css", "p { --x: m10| }"), []);
    let replaced = |label: &str, text: &str| vec![(label.to_owned(), text.to_owned())];
    assert_eq!(offered("css", "p { color: #f| }"), replaced("#fff", "#f"));
    assert_eq!(
        offered("css", "p { color: red !i| }"),
        replaced("!important", "!i")
    );
}

#[test]
fn a_dash_starts_no_abbreviation() {
    // The official server offers `item` in the place of `-item` here.
    assert_eq!(offered("scss", "p { &-item| {} }"), []);
}
