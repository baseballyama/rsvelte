use super::matched;

#[test]
fn a_pattern_gives_what_its_star_stands_for() {
    for (pattern, specifier, expected) in [
        ("~/*", "~/C.svelte", Some((2, "C.svelte"))),
        ("*", "dep/C.svelte", Some((0, "dep/C.svelte"))),
        ("~/*.svelte", "~/C.svelte", Some((2, "C"))),
        ("a*a", "a", None),
        ("~", "~", Some((usize::MAX, ""))),
        ("~", "~/C.svelte", None),
        ("*.svelte", "C.js", None),
    ] {
        assert_eq!(
            matched(pattern, specifier),
            expected,
            "{pattern} {specifier}"
        );
    }
}
