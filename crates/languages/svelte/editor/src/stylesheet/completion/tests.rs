use super::*;

/// The labels of the completions at each `|` in the style sheet `sheet`, the first few of each.
fn labels(sheet: &str) -> Vec<Vec<String>> {
    let mut text = String::from("<style>");
    let mut offsets = Vec::new();
    for (index, part) in sheet.split('|').enumerate() {
        if index > 0 {
            offsets.push(text.len() as u32);
        }
        text.push_str(part);
    }
    text.push_str("</style>");
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let source = Source::of(&component, &text).expect("has a style sheet");
    (offsets.iter())
        .map(|&offset| {
            let items = completions(source, &text, offset, true, &[]).expect("in the sheet");
            (items.items)
                .iter()
                .take(3)
                .map(|item| item.label.clone())
                .collect()
        })
        .collect()
}

#[test]
fn completes_selectors_properties_and_values() {
    assert_eq!(
        labels("a|.b { |color: |red; } @|media x {}"),
        [
            vec![":active", ":any-link", ":checked"],
            vec!["additive-symbols", "align-content", "align-items"],
            vec!["aliceblue", "antiquewhite", "aqua"],
            vec!["@charset", "@counter-style", "@font-face"],
        ]
    );
}

#[test]
fn the_custom_properties_of_another_sheet_complete_where_a_value_does() {
    let theme = ":root { --accent: red; --gap: 4px }\n.dark { --accent: blue; color: red }\n";
    let declared = custom_properties(theme, Language::Standard);
    let globals: Vec<Global> = (declared.into_iter())
        .map(|(name, value)| Global {
            name,
            value,
            file: "theme.css".to_owned(),
        })
        .collect();
    let offered = |text: &str| -> Vec<(String, String)> {
        let offset = text.find('^').expect("a cursor") as u32;
        let text = text.replacen('^', "", 1);
        let component = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text)
            .expect("parses");
        let source = Source::of(&component, &text).expect("has a style sheet");
        let found = completions(source, &text, offset, true, &globals).expect("in the sheet");
        (found.items.into_iter())
            .filter(|item| item.detail.as_deref() == Some("theme.css"))
            .map(|item| (item.label, item.edit.0.text(&text).to_owned()))
            .collect()
    };
    let values = |typed: &str| {
        [("var(--accent)", typed), ("var(--gap)", typed)]
            .map(|(label, typed)| (label.to_owned(), typed.to_owned()))
    };
    assert_eq!(offered("<style>p { color: ^ }</style>"), values(""));
    assert_eq!(offered("<style>p { color: va^ }</style>"), values("va"));
    let scss = "<style lang=\"scss\">p { color: ^ }</style>";
    assert_eq!(offered(scss), values(""));
    // The sheet's own one hides the global one.
    assert_eq!(
        offered("<style>p { --gap: 1px; color: var(--^) }</style>"),
        [("--accent".to_owned(), "--".to_owned())]
    );
    assert_eq!(offered("<style>p { ^ }</style>"), []);
}
