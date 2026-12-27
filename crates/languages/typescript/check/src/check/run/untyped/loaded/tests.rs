use super::matches;

#[test]
fn a_pattern_takes_what_its_star_stands_for() {
    for (pattern, specifier, expected) in [
        ("~/*", "~/C.svelte", true),
        ("*", "dep/C.svelte", true),
        ("a*a", "a", false),
        ("~", "~", true),
        ("~", "~/C.svelte", false),
        ("*.svelte", "C.js", false),
    ] {
        assert_eq!(
            matches(pattern, specifier),
            expected,
            "{pattern} {specifier}"
        );
    }
}
