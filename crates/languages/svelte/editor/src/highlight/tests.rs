use super::*;

/// What `find` gives at the `^` of `marked`, as the text of each span.
fn at<T>(marked: &str, find: impl FnOnce(&Component, &str, u32) -> T) -> (String, T) {
    let offset = marked.find('^').expect("a cursor") as u32;
    let text = marked.replacen('^', "", 1);
    let component = rsvelte_svelte_syntax::parse::parse_for_editor(&text).expect("parses");
    let found = find(&component, &text, offset);
    (text, found)
}

fn words(marked: &str) -> Option<Vec<String>> {
    let (text, found) = at(marked, keywords);
    found.map(|found| {
        (found.into_iter())
            .map(|span| span.text(&text).to_owned())
            .collect()
    })
}

fn names(marked: &str) -> Option<(u32, Option<u32>)> {
    let (_, found) = at(marked, |component, text, offset| {
        tag_names(&Markup::new(component, text), text, offset)
    });
    found.map(|(start, end)| (start.start_offset, end.map(|end| end.start_offset)))
}

#[test]
fn a_keyword_highlights_those_of_its_own_block() {
    let nested = "{#^if a}{#if b}c{:else}d{/if}{:else if e}f{:else}g{/if}";
    let all = ["#if", ":else if", ":else", "/if"];
    assert_eq!(words(nested).unwrap_or_default(), all);
    assert_eq!(
        words("{#if a}{#if b}c{:el^se}d{/if}{:else}e{/if}").unwrap_or_default(),
        ["#if", ":else", "/if"]
    );
    assert_eq!(
        words("{#each a as b}c{:else}d{/each^}").unwrap_or_default(),
        ["#each", ":else", "/each"]
    );
    assert_eq!(
        words("{#await a}b{:th^en c}d{:catch e}f{/await}").unwrap_or_default(),
        ["#await", ":then", ":catch", "/await"]
    );
    assert_eq!(
        words("{#await a th^en b}c{/await}").unwrap_or_default(),
        ["#await", "then", "/await"]
    );
    assert_eq!(words("{@ht^ml a}").unwrap_or_default(), ["@html"]);
}

#[test]
fn nothing_else_highlights_a_block() {
    assert_eq!(words("{#if a^b}c{/if}"), None);
    assert_eq!(words("{#if a}b^c{/if}"), None);
    assert_eq!(words("{#i^f a}b"), None);
}

#[test]
fn a_tag_name_finds_both_tags_of_its_element() {
    assert_eq!(names("<d^iv><p>a</p></div>"), Some((1, Some(15))));
    assert_eq!(names("<div><p>a</p></d^iv>"), Some((1, Some(15))));
    assert_eq!(names("<br^ />"), Some((1, None)));
    assert_eq!(names("<div cl^ass=\"a\"></div>"), None);
    assert_eq!(names("<div>a^b</div>"), None);
    assert_eq!(names("<But^ton></Button>"), None);
    assert_eq!(names("<ui.but^ton></ui.button>"), None);
}
