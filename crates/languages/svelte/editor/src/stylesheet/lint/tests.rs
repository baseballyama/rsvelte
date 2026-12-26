use rsvelte_kernel::source::positions::{LineBreaks, LineIndex};

/// The lint findings in `text`'s style sheet, a line each.
fn found(text: &str) -> Vec<String> {
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    (crate::stylesheet::diagnostics(&component, text).iter())
        .map(|d| {
            let at = lines.line_column(d.span.start_offset);
            format!(
                "{}:{} {:?} {}",
                at.line,
                at.column + 1,
                d.severity,
                d.message
            )
        })
        .collect()
}

/// A sheet with the findings svelte-check 4.7.8 reports in it.
#[test]
fn reports_what_svelte_check_reports() {
    let text = "<p class=\"a b c d e f g\">a</p>
<style>
\t.a { colr: red; }
\t.b {}
\t.c { -webkit-appearance: none; -webkit-user-select: none; user-select: none; }
\t.d { display: inline-block; float: left; }
\t.e { display: block; vertical-align: top; }
\t@font-face { font-family: x; }
\t@-webkit-keyframes spin { from { opacity: 0; } }
\t@foo bar;
\t.g::-webkit-scrollbar { -webkit-appearance: none; }
\t.g { --custom: 1; -moz-foo: 2; COLOR: red; Colr: blue; }
\t:global(.x) {}
</style>
";
    assert_eq!(
        found(text),
        [
            "3:7 Warning Unknown property: 'colr'",
            "4:2 Warning Do not use empty rulesets",
            "5:7 Warning Also define the standard property 'appearance' for compatibility",
            "6:30 Warning inline-block is ignored due to the float. If 'float' has a value other \
             than 'none', the box is floated and 'display' is treated as 'block'",
            "7:23 Warning Property is ignored due to the display. With 'display: block', \
             vertical-align should not be used.",
            "8:2 Warning @font-face rule must define 'src' and 'font-family' properties",
            "10:2 Warning Unknown at rule @foo",
            "12:45 Warning Unknown property: 'Colr'",
            "13:2 Warning Do not use empty rulesets",
            "9:2 Warning Always define standard rule '@keyframes' when defining keyframes.",
        ]
    );
}

/// Vendors' properties, with the findings svelte-check 4.7.8 reports: a suffix keeps the case it
/// is written in, and a pseudo-element of the vendor around the rule excuses it.
#[test]
fn reports_a_vendors_property_without_its_standard_one() {
    let text = "<p class=\"a b c d e\">a</p>
<style>
\t.a { --x: 1; -webkit-appearance: none; }
\t.b { -WEBKIT-Appearance: none; Appearance: none; }
\t.c::-webkit-scrollbar { -webkit-appearance: none; }
\t.d { -moz-appearance: none; appearance: none; zork: 1; }
\t.e { -ms-user-select: none; -webkit-user-select: none; }
\t.e:hover { .a { -webkit-appearance: none; } }
\t.c::-moz-selection { .x & { -moz-appearance: none; } }
</style>
";
    assert_eq!(
        found(text),
        [
            "3:15 Warning Also define the standard property 'appearance' for compatibility",
            "4:7 Warning Also define the standard property 'Appearance' for compatibility",
            "6:48 Warning Unknown property: 'zork'",
            "7:7 Warning Also define the standard property 'user-select' for compatibility",
            "7:30 Warning Also define the standard property 'user-select' for compatibility",
            "8:18 Warning Also define the standard property 'appearance' for compatibility",
        ]
    );
}

/// SCSS and Less sheets with what `vscode-css-languageservice` 6.3.10's `doValidation` reports in
/// them with its default settings, as svelte-check runs it.
const DIALECTS: &str = include_str!("dialects.json");

#[test]
fn reports_what_the_language_service_reports_in_scss_and_less() {
    let cases: serde_json::Value = serde_json::from_str(DIALECTS).expect("JSON");
    let mut wrong = Vec::new();
    for case in cases.as_array().expect("cases") {
        let (lang, sheet) = (
            case["lang"].as_str().expect("lang"),
            case["sheet"].as_str().expect("sheet"),
        );
        let open = format!("<style lang=\"{lang}\">");
        let text = format!("{open}{sheet}</style>\n");
        let component = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text)
            .expect("parses");
        let start = open.len() as u32;
        let found: Vec<String> = (crate::stylesheet::diagnostics(&component, &text).iter())
            .map(|d| {
                let (from, to) = (d.span.start_offset - start, d.span.end_offset - start);
                format!("{from}..{to} {} {}", d.code, d.message)
            })
            .collect();
        let expected: Vec<&str> = (case["diagnostics"].as_array().expect("diagnostics").iter())
            .map(|d| d.as_str().expect("diagnostic"))
            .collect();
        if found != expected {
            wrong.push(format!(
                "{lang} {sheet:?}\n  expected {expected:?}\n  found    {found:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
