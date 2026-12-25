#![expect(
    clippy::literal_string_with_formatting_args,
    reason = "snippets write tab stops as `${1:name}`"
)]

use std::path::Path;

use super::*;

/// The snippets of the official extension that `oracle vscode-grammar` vendors, by name.
fn upstream(file: &str) -> serde_json::Map<String, serde_json::Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../apps/vscode/upstream/snippets")
        .join(file);
    let text = std::fs::read_to_string(&path).expect("the vendored snippets");
    serde_json::from_str(&text).expect("JSON")
}

/// Each snippet as `prefix`, description and text, the name standing for an absent prefix, in
/// order.
fn listed(snippets: &serde_json::Map<String, serde_json::Value>) -> Vec<(String, String, String)> {
    let mut listed = (snippets.iter())
        .map(|(name, snippet)| {
            let text = |key: &str| snippet[key].as_str().map(str::to_owned);
            let body: Vec<&str> = (snippet["body"].as_array().expect("lines").iter())
                .map(|line| line.as_str().expect("a line"))
                .collect();
            (
                text("prefix").unwrap_or_else(|| name.clone()),
                text("description").expect("a description"),
                body.join("\n"),
            )
        })
        .collect::<Vec<_>>();
    listed.sort();
    listed
}

/// Ours, in the order of their names, as the vendored JSON reads.
fn ours(snippets: &[Snippet]) -> Vec<(String, String, String)> {
    let mut listed: Vec<_> = (snippets.iter())
        .map(|s| (s.prefix.into(), s.description.into(), s.body.into()))
        .collect();
    listed.sort();
    listed
}

#[test]
fn the_snippets_are_the_official_extensions() {
    assert_eq!(ours(BLOCKS), listed(&upstream("svelte.json")));
    assert_eq!(ours(TYPESCRIPT), listed(&upstream("typescript.json")));
    let mut javascript = listed(&upstream("javascript.json"));
    let matcher = (javascript.iter_mut())
        .find(|snippet| snippet.0 == "kitParamMatcher")
        .expect("the param matcher");
    matcher.2 = matcher.2.replace(
        "{import('./\\$types').ParamMatcher */",
        "{import('@sveltejs/kit').ParamMatcher} */",
    );
    assert_eq!(ours(JAVASCRIPT), javascript);
}

#[test]
fn sveltekit_exports_complete_where_a_word_starts_a_line() {
    let text = "import x from 'y';\n\tkitL\nconst a = kit";
    let at = text.find("kitL").expect("typed") as u32;
    let items = in_script(text, at + 4, true);
    assert_eq!(items.len(), 4);
    assert_eq!(items[2].label, "kitLoad");
    assert_eq!(items[2].span, Span::new(at, at + 4));
    assert!(
        items[2]
            .new_text
            .starts_with("export const load: ${1|PageLoad")
    );
    assert_eq!(items[2].kind, Kind::Snippet);
    assert!(
        in_script(text, at, false)[0]
            .new_text
            .starts_with("/** @type")
    );
    assert_eq!(in_script(text, text.len() as u32, true).len(), 0);
}

fn surrounded(text: &str, selected: &str) -> Vec<Surround> {
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let start = text.find(selected).expect("selected") as u32;
    surround(
        &component,
        text,
        Span::new(start, start + selected.len() as u32),
    )
}

#[test]
fn a_block_surrounds_nodes_and_their_text() {
    let text = "<div>\n\t<p>a</p>\n\t<p>b $x</p>\n</div>\n";
    let blocks = surrounded(text, "\t<p>a</p>\n\t<p>b $x</p>\n");
    assert_eq!(blocks.len(), 6);
    let start = text.find("<p>a").expect("p") as u32;
    assert_eq!(blocks[0].span, Span::new(start, start + 21));
    assert_eq!(
        blocks[0].snippet,
        "{#if ${1:condition}}\n\t<p>a</p>\n\t<p>b \\$x</p>$0\n{/if}"
    );
    assert_eq!(
        blocks[0].plain,
        "{#if condition}\n\t\t<p>a</p>\n\t\t<p>b $x</p>\n\t{/if}"
    );
    assert_eq!(
        blocks[2].plain,
        "{#await promise then }\n\t\t<p>a</p>\n\t\t<p>b $x</p>\n\t{/await}"
    );
    assert_eq!(
        surrounded(text, "b $")[3].plain,
        "{#each array as item}\n\t\tb $\n\t{/each}"
    );
}

#[test]
fn no_block_surrounds_part_of_a_tag_or_of_two_fragments() {
    let text =
        "<script>\n\tlet a = 1;\n</script>\n<div class=\"x\">\n\t<p>a</p>\n</div>\n<p>b</p>\n{a}\n";
    assert_eq!(surrounded(text, "let a").len(), 0);
    assert_eq!(surrounded(text, "class=\"x\"").len(), 0);
    assert_eq!(surrounded(text, "<p>a</p>\n</div>\n<p>b").len(), 0);
    assert_eq!(surrounded(text, "{a").len(), 0);
    assert_eq!(surrounded(text, "<div").len(), 0);
    assert_eq!(surrounded(text, "<p>a</p>").len(), 6);
    assert_eq!(surrounded(text, "<p>b</p>\n{a}").len(), 6);
}
