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
    let sheet = crate::stylesheet::of(&component, &text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    (offsets.iter())
        .map(|&offset| {
            let items = completions(sheet, &text, offset, true).expect("in the sheet");
            items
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
