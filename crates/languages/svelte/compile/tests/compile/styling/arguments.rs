use rsvelte_stylesheet_compile::scope::RenderMode;

use super::scope_rules;

/// The style sheet of `rules` in `mode`, with the scope `svelte-h`.
fn render_rules(markup: &str, rules: &str, mode: RenderMode) -> String {
    let source = format!("{markup}<style>{rules}</style>");
    super::super::analyzed(&source, "test.svelte", |input, _, analysis| {
        rsvelte_stylesheet_compile::scope::render(
            input.component.source_text,
            input.component.style.expect("a stylesheet"),
            &analysis.stylesheet_used,
            &analysis.stylesheet_scoped,
            "svelte-h",
            mode,
        )
    })
    .expect("valid component")
}

#[test]
fn arguments_are_marked_up_to_the_first_selector_an_element_misses() {
    for (markup, input, expected) in [
        (
            "<p></p>",
            "p:is(:is(p) p){color:red}",
            "p.svelte-h:is(:is(/* (unused) p*/) p:where(.svelte-h)){color:red}",
        ),
        (
            "<p></p>",
            "p:is(:is(p) p,p){color:red}",
            "p.svelte-h:is(:is(/* (unused) p*/) p:where(.svelte-h),p:where(.svelte-h)){color:red}",
        ),
        (
            "<p></p>",
            "p:is(p).missing,p{color:red}",
            "/* (unused) p:is(p.svelte-h).missing,*/p.svelte-h{color:red}",
        ),
        (
            "<p></p>",
            ":is(p).missing:not(p),p{color:red}",
            "/* (unused) :is(p.svelte-h).missing:not(p),*/p.svelte-h{color:red}",
        ),
        (
            "<p></p>",
            "p:is(p:not(q) q){color:red}",
            "p.svelte-h:is(p:where(.svelte-h):not(/* (unused) q*/) q:where(.svelte-h)){color:red}",
        ),
        (
            "<p></p>",
            "p:is(:not(q) p){color:red}",
            "p.svelte-h:is(:where(.svelte-h):not(/* (unused) q*/) p:where(.svelte-h)){color:red}",
        ),
        (
            "<p><b></b></p>",
            "p:has(b).missing,p{color:red}",
            "/* (unused) p:has(b.svelte-h).missing,*/p.svelte-h{color:red}",
        ),
        (
            "<p><b></b></p>",
            "p:has(q :is(b)),p:has(:is(p) b),b{color:red}",
            "/* (unused) p:has(q :is(b)),p:has(:is(p) b),*/b.svelte-h{color:red}",
        ),
        (
            "<p><b></b></p>",
            ":host p,b:has(b){color:red}",
            ":host p.svelte-h,b.svelte-h:has(b:where(.svelte-h)){color:red}",
        ),
        (
            "<p></p>",
            ":is(p):root p{color:red}",
            ":is(p):root p.svelte-h{color:red}",
        ),
        (
            "<div class=\"a\"><p class=\"b\"></p><b></b></div>",
            ":global(.a) ~ *:has(~ :has(+ :global(.b) div) .b){color:red}",
            "/* (unused) :global(.a) ~ *:has(~ :has(+ :global(.b) div) .b){color:red}*/",
        ),
    ] {
        assert_eq!(scope_rules(markup, input), expected, "{input}");
    }
}

#[test]
fn arguments_of_global_compounds_are_kept_and_removed_ones_take_their_globals_along() {
    for (input, preserved, minified) in [
        (
            ":root:not(:where(.dark)) p{color:red}",
            ":root:not(:where(.dark)) p.svelte-h{color:red}",
            ":root:not(:where(.dark)) p.svelte-h{color:red}",
        ),
        (
            ":root:not(:has(.a)) p{color:red}",
            ":root:not(:has(.a)) p.svelte-h{color:red}",
            ":root:not(:has(.a)) p.svelte-h{color:red}",
        ),
        (
            ":global(html):not(:is(.dark,.a)) p{color:red}",
            "html:not(:is(.dark,.a)) p.svelte-h{color:red}",
            "html:not(:is(.dark,.a)) p.svelte-h{color:red}",
        ),
        (
            ":host:not(:not(.a)) p{color:red}",
            ":host:not(:not(.a)) p.svelte-h{color:red}",
            ":host:not(:not(.a)) p.svelte-h{color:red}",
        ),
        (
            "p:is(:global(.t):not(:is(.dark)) p){color:red}",
            "p.svelte-h:is(.t:not(:is(.dark)) p:where(.svelte-h)){color:red}",
            "p.svelte-h:is(.t:not(:is(.dark)) p:where(.svelte-h)){color:red}",
        ),
        (
            ":root:not(:where(.a:global(.b))) p{color:red}",
            ":root:not(:where(.a.b)) p.svelte-h{color:red}",
            ":root:not(:where(.a.b)) p.svelte-h{color:red}",
        ),
        (
            "p:is(:is(p:global(.a)) p){color:red}",
            "p.svelte-h:is(:is(/* (unused) p.a*/) p:where(.svelte-h)){color:red}",
            "p.svelte-h:is(:is() p:where(.svelte-h)){color:red}",
        ),
        (
            "p:is(p,q:global(.a)){color:red}",
            "p.svelte-h:is(p:where(.svelte-h) /* (unused) q.a*/){color:red}",
            "p.svelte-h:is(p:where(.svelte-h)){color:red}",
        ),
        (
            "p:not(q:global(.a)){color:red}",
            "p.svelte-h:not(q.a){color:red}",
            "p.svelte-h:not(q.a){color:red}",
        ),
    ] {
        assert_eq!(scope_rules("<p></p>", input), preserved, "{input}");
        assert_eq!(
            render_rules("<p></p>", input, RenderMode::Minify),
            minified,
            "{input}"
        );
    }
}
