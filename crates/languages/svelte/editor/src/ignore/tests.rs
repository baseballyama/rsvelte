use super::*;

/// The text with the comment that ignores `code` at the first `warned` inserted.
fn ignored(text: &str, warned: &str, code: &str) -> Option<String> {
    let component =
        rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(text).expect("parses");
    let start = text.find(warned)? as u32;
    let (at, comment) = svelte_ignore(
        &component,
        text,
        Span::new(start, start + warned.len() as u32),
        code,
    )?;
    Some(format!(
        "{}{comment}{}",
        &text[..at as usize],
        &text[at as usize..]
    ))
}

#[test]
fn in_markup_the_comment_goes_on_the_line_of_the_innermost_element_or_block() {
    let text = "<div>\n\t{#if a}\n\t\t<p>x <img src=\"a.png\" /></p>\n\t{/if}\n</div>\n";
    assert_eq!(
        ignored(text, "<img src=\"a.png\" />", "a11y_missing_attribute").as_deref(),
        Some(
            "<div>\n\t{#if a}\n\t\t<!-- svelte-ignore a11y_missing_attribute -->\n\
             \t\t<p>x <img src=\"a.png\" /></p>\n\t{/if}\n</div>\n"
        )
    );
    // An attribute's warning goes before its element, which starts on an earlier line.
    let text = "<section>\n\t<button\n\t\tonclick={f}\n\t>x</button>\n</section>\n";
    assert_eq!(
        ignored(text, "onclick={f}", "a11y_click_events_have_key_events").as_deref(),
        Some(
            "<section>\n\t<!-- svelte-ignore a11y_click_events_have_key_events -->\n\
             \t<button\n\t\tonclick={f}\n\t>x</button>\n</section>\n"
        )
    );
}

#[test]
fn in_a_script_the_comment_is_a_line_comment_before_the_innermost_node() {
    let text = "<script>\n\tlet a = $state(1);\n\tconst b = {\n\t\tc: a,\n\t};\n</script>\n";
    assert_eq!(
        ignored(text, "c: a", "state_referenced_locally").as_deref(),
        Some(
            "<script>\n\tlet a = $state(1);\n\tconst b = {\n\
             \t\t// svelte-ignore state_referenced_locally\n\
             \t\tc: a,\n\t};\n</script>\n"
        )
    );
}

#[test]
fn nothing_ignores_a_warning_in_the_style_sheet() {
    let text = "<p>x</p>\n<style>\n\t.a { color: red; }\n</style>\n";
    assert_eq!(ignored(text, ".a", "css_unused_selector"), None);
}
