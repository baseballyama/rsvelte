//! The end of the root, which the plugin trims down into its last child.

use super::*;

// prettier-plugin-svelte 4.2.0 trims the end of the root, down into its last block, so a block
// that is the root's only child prints on one line where it fits.
#[test]
fn the_roots_only_block_breaks_only_where_it_does_not_fit_as_the_plugin_prints_it() {
    for source in [
        "{#if a} x {/if}\n",
        "{#if a}x{:else} y {/if}\n",
        "{#each xs as x} {x} {/each}\n",
        "{#if a} x {/if} \n",
    ] {
        assert_eq!(
            formatted(source),
            format!("{}\n", source.trim_end()),
            "{source:?}"
        );
    }
    // The outer block's break goes, and the inner one's stays.
    assert_eq!(
        formatted("{#if a}{#if b} x {/if}{/if}\n"),
        "{#if a}{#if b}\n    x\n  {/if}{/if}\n"
    );
    // Beside another child, the list's own break goes instead, and the block's stays.
    for (source, expected) in [
        (
            "{#if a} x {/if}\n<p></p>\n",
            "{#if a}\n  x\n{/if}\n<p></p>\n",
        ),
        ("<p></p>{#if a} x {/if}\n", "<p></p>\n{#if a}\n  x\n{/if}\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}
