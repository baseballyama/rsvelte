use rsvelte_svelte_syntax::parse::parse_for_editor;

use super::*;

/// The text without its `^`, and where that was.
fn cursor(marked: &str) -> (String, u32) {
    let offset = marked.find('^').expect("a cursor");
    (marked.replacen('^', "", 1), offset as u32)
}

fn offered(marked: &str) -> Vec<Completion> {
    let (text, offset) = cursor(marked);
    let component = parse_for_editor(&text).expect("an editor's parse reads it");
    completions(&component, &text, offset)
}

fn labels(marked: &str) -> Vec<String> {
    offered(marked).into_iter().map(|item| item.label).collect()
}

/// The text once the completion `label` is in.
fn completed(marked: &str, label: &str) -> String {
    let (text, _) = cursor(marked);
    let items = offered(marked);
    let item = items.iter().find(|item| item.label == label);
    let item = item.expect("the completion is offered");
    let (before, after) = (
        &text[..item.span.start_offset as usize],
        &text[item.span.end_offset as usize..],
    );
    format!("{before}{}{after}", item.new_text)
}

/// The first line of the hover, and the text it covers.
fn shown_at(marked: &str) -> Option<(String, String)> {
    let (text, offset) = cursor(marked);
    let component = parse_for_editor(&text).expect("an editor's parse reads it");
    let found = hover(&component, &text, offset)?;
    let Contents::Markup { value, .. } = found.contents else {
        panic!("the documentation is markdown");
    };
    let line = value.lines().next()?.to_owned();
    Some((line, found.span.text(&text).to_owned()))
}

#[test]
fn a_number_sign_offers_the_blocks() {
    let blocks = ["if", "each", "await :then", "await then", "key", "snippet"];
    for text in [
        "{#^}",
        "{#^",
        "<p>{#e^}</p>",
        "a\n{ #^ }\n<p>b</p>",
        "{#if^}",
    ] {
        assert_eq!(labels(text), blocks, "{text}");
    }
}

#[test]
fn a_block_comes_with_its_end() {
    assert_eq!(
        completed("{#e^}", "each"),
        "{#each $1 as $2}\n\t$3\n{/each}"
    );
    assert_eq!(completed("{#^ <p>", "if"), "{#if $1}\n\t$2\n{/if} <p>");
}

#[test]
fn an_at_sign_offers_the_special_tags() {
    let tags = ["html", "debug", "const", "render", "attach"];
    for text in ["{@^}", "{@^", "<p>{@h^}</p>", "<p {@^}>a</p>", "<p {@^"] {
        assert_eq!(labels(text), tags, "{text}");
    }
    assert_eq!(completed("<p {@at^}>", "attach"), "<p {@attach}>");
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the texts are blocks of a component"
)]
fn a_colon_and_a_slash_go_on_from_the_block_they_are_in() {
    for (text, expected) in [
        ("{#if a}{:^}{/if}", &["else", "else if"][..]),
        ("{#if a}<p>b</p>{:e^}", &["else", "else if"]),
        ("{#each a as b}{:^}{/each}", &["else"]),
        ("{#await a}{:^}{/await}", &["then", "catch"]),
        ("{#key a}{:^}{/key}", &[]),
        ("{#if a}{/^}", &["if"]),
        ("{#if a}{#each b as c}d{/^}{/if}", &["each"]),
        ("{#if a}{#each b as c}d{/each}{/^}", &["if"]),
        ("{#if a}<p>{/^}</p>{/if}", &["if"]),
        ("{#await a}{:then b}{/^}", &["await"]),
        ("{#key a}{/k^}", &["key"]),
        ("{#snippet a()}{/^}", &["snippet"]),
        ("{#if a}{/if}{/^}", &[]),
        ("{:^}", &[]),
        ("<!-- {#if a} -->{/^}", &[]),
    ] {
        assert_eq!(labels(text), expected, "{text}");
    }
    assert_eq!(completed("{#if a}{:e^}", "else if"), "{#if a}{:else if}");
}

#[test]
fn a_script_a_style_sheet_and_text_offer_nothing() {
    for text in [
        "<script>let a = '{#^';</script>",
        "<style>a::before { content: '{#^' }</style>",
        "<p>a #^</p>",
        "{a}^",
        "{#if a^}{/if}",
    ] {
        assert_eq!(labels(text), [""; 0], "{text}");
    }
}

#[test]
fn a_comment_offers_the_components_documentation() {
    for text in ["<!--^-->", "<!-- ^", "<!-- @^ -->", "<!-- comp^ -->"] {
        assert_eq!(labels(text), ["@component"], "{text}");
    }
    assert_eq!(
        completed("<!-- @c^-->", "@component"),
        "<!-- @component\n$1\n-->"
    );
    assert_eq!(labels("<!-- note^ -->"), [""; 0]);
}

#[test]
fn a_bar_offers_the_modifiers_that_go_with_the_others() {
    assert_eq!(labels("<p on:click|^>").len(), MODIFIERS.len());
    assert_eq!(
        labels("<p on:click|preventDefault|^={a}>"),
        [
            "stopPropagation",
            "nonpassive",
            "capture",
            "once",
            "self",
            "trusted"
        ]
    );
    assert_eq!(
        completed("<p on:click|on^={a}>", "once"),
        "<p on:click|once={a}>"
    );
    assert_eq!(labels("<P on:click|^>"), [""; 0]);
    assert_eq!(labels("<p on:cl^ick|once>"), [""; 0]);
}

#[test]
fn a_hover_shows_what_a_block_or_a_tag_does() {
    for (text, expected) in [
        ("{#i^f a}{/if}", Some(("`{#if ...}`\\", "#if"))),
        ("{#if a}{^/if}", Some(("`{#if ...}`\\", "/if"))),
        ("{#if a}{:els^e}{/if}", Some(("`{#if ...}`\\", ":else"))),
        ("{#if a}{:else i^f b}{/if}", Some(("`{#if ...}`\\", "if"))),
        (
            "{#each a as b}{:else^}{/each}",
            Some(("`{#each ...}`\\", ":else")),
        ),
        (
            "{#await a}{:th^en b}{/await}",
            Some(("`{#await ...}`\\", ":then")),
        ),
        ("{@ht^ml a}", Some(("`{@html ...}`\\", "@html"))),
        (
            "<p {@att^ach a}></p>",
            Some(("`{@attach ...}`\\", "@attach")),
        ),
        ("{#each a ^as b}{/each}", None),
        ("{#if a^}{/if}", None),
        ("{#i^}", None),
        (
            "<p on:click|on^ce={a}>",
            Some(("`once` event modifier", "once")),
        ),
    ] {
        let found = shown_at(text);
        let found = (found.as_ref()).map(|(line, covered)| (line.as_str(), covered.as_str()));
        assert_eq!(found, expected, "{text}");
    }
}

#[test]
fn an_attributes_name_goes_in_a_start_tag_and_in_no_attribute() {
    for (text, between) in [
        ("<P ^ />", true),
        ("<P a={1} ^></P>", true),
        ("<P ^", true),
        ("<P^ />", false),
        ("<P a={{ ^ }} />", false),
        ("<P></P> ^", false),
        ("{#if a}<P ^ />{/if}", true),
    ] {
        let offset = text.find('^').expect("a cursor");
        let text = text.replace('^', "");
        let component = parse_for_editor(&text).expect("an editor's parse reads it");
        assert_eq!(
            between_attributes(&component, &text, offset as u32),
            between,
            "{text}"
        );
    }
}
