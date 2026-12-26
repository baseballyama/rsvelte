use super::*;

/// What is offered at the `|` of `marked`: each label with the text it replaces.
fn offered(marked: &str) -> Vec<(String, String)> {
    let offset = marked.find('|').expect("a cursor");
    let text = marked.replacen('|', "", 1);
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let markup = Markup::new(&component, &text);
    let settings = Settings::default();
    expansions(
        &markup,
        &text,
        offset as u32,
        &settings,
        &mut Random::new(1),
    )
    .into_iter()
    .map(|(span, item)| (item.label, span.text(&text).to_owned()))
    .collect()
}

fn one(text: &str) -> Vec<(String, String)> {
    vec![(text.to_owned(), text.to_owned())]
}

#[test]
fn an_abbreviation_starts_in_the_text_the_cursor_is_in() {
    assert_eq!(offered("<p>\n\tul>li.a|\n</p>"), one("ul>li.a"));
    assert_eq!(offered("<p>x.a|</p>"), one("x.a"));
    assert_eq!(offered("{#if x}x.a|{/if}"), one("x.a"));
    assert_eq!(offered("{x}x.a|"), one("x.a"));
    assert_eq!(offered("<p>日本 x.a|</p>"), one("x.a"));
    assert_eq!(offered("<p>\ry\rx.a|\rz</p>"), one("x.a"));
}

#[test]
fn nothing_is_an_abbreviation_outside_a_text() {
    for marked in [
        "{x.a|}",
        "<p title=x.a|></p>",
        "<p x.a|></p>",
        "{#if x.a|}{/if}",
        "<!-- x.a| -->",
        "<script>\n\tx.a|\n</script>",
        "<style>\n\tx.a| {}\n</style>",
        "<svelte:head><script>x.a|</script></svelte:head>",
        "<div><style>x.a|</style></div>",
    ] {
        assert_eq!(offered(marked), [], "{marked}");
    }
}
