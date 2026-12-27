use super::replaced;

#[test]
fn a_character_the_star_stands_for_is_replaced() {
    for (specifier, pattern, at) in [
        ("./C.svelte", "*.svelte", Some(2)),
        ("$lib/a/C.svelte", "$lib/*", Some(14)),
        // The path a star stands for may end in a character of several bytes.
        ("./é.svelte", "*.svelte", Some(1)),
        ("é.svelte", "*.svelte", None),
        (".svelte", "*.svelte", None),
        ("dep/C.svelte", "dep/C.svelte", None),
    ] {
        assert_eq!(replaced(specifier, pattern), at, "{specifier} {pattern}");
    }
}
