use super::*;

fn listed_of(sheet: &str) -> String {
    let text = format!("<div class=\"a\"></div>\n<style>\n{sheet}\n</style>\n");
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text).expect("parses");
    let sheet = crate::stylesheet::of(&component, &text)
        .expect("reads as CSS")
        .expect("has a style sheet");
    listed(sheet, &text)
}

/// What `vscode-css-languageservice` 6.3.10 highlights at each place.
#[test]
fn highlights_as_the_language_service() {
    let sheet = "\t.a { color: red; --x: 1px; animation: spin 1s; }\n\
                 \t.a, div > .a { margin: var(--x); color: red }\n\
                 \t@keyframes spin { from { color: red } }";
    let expected = [
        "2:1 2:1-2:3 3 3:1-3:3 3 3:11-3:13 2",
        "2:3 2:1-2:3 3 3:1-3:3 3 3:11-3:13 2",
        "2:6 2:6-2:11 2 3:34-3:39 2 4:26-4:31 2",
        "2:11 2:6-2:11 2 3:34-3:39 2 4:26-4:31 2",
        "2:13 2:13-2:16 2 3:41-3:44 2 4:33-4:36 2",
        "2:16 2:13-2:16 2 3:41-3:44 2 4:33-4:36 2",
        "2:18 2:18-2:21 3 3:28-3:31 2",
        "2:21 2:18-2:21 3 3:28-3:31 2",
        "2:23 2:23-2:26 2",
        "2:26 2:23-2:26 2",
        "2:28 2:28-2:37 2",
        "2:37 2:28-2:37 2",
        "2:39 2:39-2:43 2 4:12-4:16 3",
        "2:46 2:44-2:46 2",
        "3:1 2:1-2:3 3 3:1-3:3 3 3:11-3:13 2",
        "3:3 2:1-2:3 3 3:1-3:3 3 3:11-3:13 2",
        "3:5 3:5-3:8 2",
        "3:11 2:1-2:3 3 3:1-3:3 3 3:11-3:13 2",
        "3:13 2:1-2:3 3 3:1-3:3 3 3:11-3:13 2",
        "3:16 3:16-3:22 2",
        "3:22 3:16-3:22 2",
        "3:24 3:24-3:27 2",
        "3:32 3:24-3:32 2",
        "3:34 2:6-2:11 2 3:34-3:39 2 4:26-4:31 2",
        "3:39 2:6-2:11 2 3:34-3:39 2 4:26-4:31 2",
        "3:41 2:13-2:16 2 3:41-3:44 2 4:33-4:36 2",
        "3:44 2:13-2:16 2 3:41-3:44 2 4:33-4:36 2",
        "4:2 4:1-4:11 3",
        "4:26 2:6-2:11 2 3:34-3:39 2 4:26-4:31 2",
        "4:31 2:6-2:11 2 3:34-3:39 2 4:26-4:31 2",
        "4:33 2:13-2:16 2 3:41-3:44 2 4:33-4:36 2",
        "4:36 2:13-2:16 2 3:41-3:44 2 4:33-4:36 2",
    ];
    let mut joined = String::new();
    for line in expected {
        joined.push_str(line);
        joined.push('\n');
    }
    assert_eq!(listed_of(sheet), joined);
}
