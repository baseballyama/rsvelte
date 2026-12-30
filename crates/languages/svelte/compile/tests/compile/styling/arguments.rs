use super::scope_rules;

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
