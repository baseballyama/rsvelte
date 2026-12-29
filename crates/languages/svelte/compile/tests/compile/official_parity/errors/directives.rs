//! Upstream's checks of `style:` modifiers, `animate:` placement, imports and rune names.

use rsvelte_svelte_compile::Target;

use super::super::compile_at;

/// A diagnostic's code and byte range.
pub(super) type Error<'a> = Option<(&'a str, (u32, u32))>;

/// Each source's outcome, from svelte 5.57.3 compiled with `runes: true`, on both targets.
pub(super) fn assert_outcomes(cases: &[(&str, Error<'_>)]) {
    for &(source, expected) in cases {
        for target in [Target::Client, Target::Server] {
            let outcome = compile_at(source, target).err();
            let expected = expected.map(|(code, at)| (code.to_owned(), at));
            assert_eq!(outcome, expected, "{source} on {target:?}");
        }
    }
}

#[test]
fn a_style_directive_takes_only_one_important_modifier() {
    assert_outcomes(&[
        ("<div style:color|important=\"red\"></div>", None),
        (
            "<div style:color|foo=\"red\"></div>",
            Some(("style_directive_invalid_modifier", (5, 26))),
        ),
        (
            "<div style:color|global=\"red\"></div>",
            Some(("style_directive_invalid_modifier", (5, 29))),
        ),
        (
            "<div style:color|important|important=\"red\"></div>",
            Some(("style_directive_invalid_modifier", (5, 42))),
        ),
    ]);
}

#[test]
fn an_animated_element_is_the_one_child_of_a_keyed_each() {
    assert_outcomes(&[
        (
            "{#each a as b (b)}<div animate:f></div>{:else}<p></p>{/each}",
            None,
        ),
        (
            "{#each a as b (b)}<!-- c -->{@const c = 1}  <div animate:f></div>{/each}",
            None,
        ),
        (
            "{#each a as b (b)}<svelte:element this=\"div\" animate:f></svelte:element>{/each}",
            None,
        ),
        (
            "<div animate:f></div>",
            Some(("animation_invalid_placement", (5, 14))),
        ),
        (
            "{#each a as b}<div animate:f></div>{/each}",
            Some(("animation_missing_key", (19, 28))),
        ),
        (
            "{#each a as b (b)}<div animate:f></div><p></p>{/each}",
            Some(("animation_invalid_placement", (23, 32))),
        ),
        (
            "{#each a as b (b)}{#if x}<div animate:f></div>{/if}{/each}",
            Some(("animation_invalid_placement", (30, 39))),
        ),
        (
            "{#each a as b (b)}<div animate:f animate:g></div>{/each}",
            Some(("animation_duplicate", (33, 42))),
        ),
    ]);
}

#[test]
fn a_start_tag_raises_the_error_of_the_attribute_written_first() {
    assert_outcomes(&[
        (
            "<div in:a transition:b animate:c></div>",
            Some(("transition_conflict", (10, 22))),
        ),
        (
            "<div animate:c in:a transition:b></div>",
            Some(("animation_invalid_placement", (5, 14))),
        ),
        (
            "<div on:click|nope animate:c></div>",
            Some(("event_handler_invalid_modifier", (5, 18))),
        ),
        (
            "<div animate:c 1a></div>",
            Some(("animation_invalid_placement", (5, 14))),
        ),
        (
            "<svelte:options runes /><div a={b, c} 1a></div>",
            Some(("attribute_invalid_sequence_expression", (32, 36))),
        ),
        (
            "<svelte:options runes /><C a={b, c} use:f />",
            Some(("attribute_invalid_sequence_expression", (30, 34))),
        ),
        (
            "<svelte:window let:z a={b} />",
            Some(("illegal_element_attribute", (21, 26))),
        ),
        (
            "<svelte:window let:z bind:value={b} />",
            Some(("let_directive_invalid_placement", (15, 20))),
        ),
        (
            "<div slot=\"a\" 1a></div>",
            Some(("slot_attribute_invalid_placement", (5, 13))),
        ),
        (
            "<div 1a slot=\"a\"></div>",
            Some(("attribute_invalid_name", (5, 7))),
        ),
        (
            "<C><b slot={a} onclick=\"b\"></b></C>",
            Some(("slot_attribute_invalid", (6, 14))),
        ),
        (
            "<C><svelte:fragment slot={a} use:b /></C>",
            Some(("slot_attribute_invalid", (20, 28))),
        ),
        (
            "<C><C slot={a} use:b /></C>",
            Some(("slot_attribute_invalid", (6, 14))),
        ),
    ]);
}

#[test]
fn an_import_runes_mode_forbids_raises_upstreams_error() {
    assert_outcomes(&[
        (
            "<script>import x from \"svelte/internal/client\";</script>",
            Some(("import_svelte_internal_forbidden", (8, 47))),
        ),
        (
            "<script>import x from \"svelte/internals\";</script>",
            Some(("import_svelte_internal_forbidden", (8, 41))),
        ),
        (
            concat!(
                "<script module>import x from \"svelte/internal\";</script>",
                "<script>import {beforeUpdate} from \"svelte\";</script>",
            ),
            Some(("import_svelte_internal_forbidden", (15, 47))),
        ),
        (
            "<script>import {onMount, beforeUpdate} from \"svelte\";</script>",
            Some(("runes_mode_invalid_import", (25, 37))),
        ),
        (
            "<script>import {afterUpdate as a} from \"svelte\";</script>",
            Some(("runes_mode_invalid_import", (16, 32))),
        ),
        (
            "<script>import \"svelte/internal\";</script>",
            Some(("import_svelte_internal_forbidden", (8, 33))),
        ),
        (
            "<script lang=\"ts\">import {type X, Y} from \"svelte/internal\";</script>",
            Some(("import_svelte_internal_forbidden", (18, 60))),
        ),
        // Types are erased before the analysis sees the import.
        (
            "<script lang=\"ts\">import type {X} from \"svelte/internal\";</script>",
            None,
        ),
        (
            "<script lang=\"ts\">import {type X} from \"svelte/internal\";</script>",
            None,
        ),
        (
            "<script lang=\"ts\">import {type beforeUpdate} from \"svelte\";</script>",
            None,
        ),
    ]);
}

#[test]
fn a_rune_is_called_by_a_name_svelte_knows() {
    assert_outcomes(&[
        (
            concat!(
                "<script>let a = $state.raw(1); let b = $derived.by(() => 1);",
                " $effect.pre(() => {}); $inspect(a).with(console.log);</script>",
            ),
            None,
        ),
        (
            "<script>let a = f($state);</script>",
            Some(("rune_missing_parentheses", (18, 24))),
        ),
        ("<script>let a = f($state.deep({}));</script>", None),
        (
            "<script>let a = f($derived.deep({}));</script>",
            Some(("state_invalid_placement", (18, 35))),
        ),
        ("<script>let a = ($state)(1);</script>", None),
        (
            "<script>import { state } from \"./s\"; let a = $state;</script>",
            None,
        ),
        (
            "<script>let a = $state;</script>",
            Some(("rune_missing_parentheses", (16, 22))),
        ),
        (
            "<script>let a = $state.raw;</script>",
            Some(("rune_missing_parentheses", (16, 26))),
        ),
        (
            "<script>let a = new $state();</script>",
            Some(("rune_missing_parentheses", (20, 26))),
        ),
        ("{$state}", Some(("rune_missing_parentheses", (1, 7)))),
        ("{$state.foo}", Some(("rune_invalid_name", (0, 12)))),
        (
            "<script>$state.foo;</script>",
            Some(("rune_invalid_name", (8, 19))),
        ),
        (
            "<script>let a = $state.raw.foo;</script>",
            Some(("rune_invalid_name", (12, 30))),
        ),
        (
            "<script>let a = x[$state];</script>",
            Some(("rune_invalid_computed_property", (16, 25))),
        ),
        (
            "<script>let a = $effect.active();</script>",
            Some(("rune_renamed", (16, 32))),
        ),
        (
            "<script>let a = $state.frozen(1);</script>",
            Some(("rune_renamed", (16, 32))),
        ),
        (
            "<script>let a = $state.is(1);</script>",
            Some(("rune_removed", (16, 28))),
        ),
    ]);
}

#[test]
fn a_block_or_derived_pattern_that_awaits_is_refused() {
    let block = "block_invalid_await";
    assert_outcomes(&[
        (
            "{#each a as { b = await 1 }}{b}{/each}",
            Some((block, (12, 27))),
        ),
        (
            "{#await a then [b = await 1]}{b}{/await}",
            Some((block, (15, 28))),
        ),
        (
            "{#await a}{:catch { b = await 1 }}{b}{/await}",
            Some((block, (18, 33))),
        ),
        ("{#each a as { b = async () => await 1 }}{b}{/each}", None),
        (
            "<script>let { b = await 1 } = $derived(a);</script>",
            Some(("derived_invalid_await", (12, 27))),
        ),
    ]);
}

#[test]
fn an_await_in_a_bind_pairs_arrow_needs_experimental_async() {
    assert_outcomes(&[
        (
            "<button onclick={async () => { await p; }}>x</button>",
            None,
        ),
        (
            "<input bind:value={() => v, (nv) => { const f = async () => { await p; }; }} />",
            None,
        ),
        (
            "<input bind:value={() => v, async (nv) => { await p; }} />",
            Some(("experimental_async", (44, 51))),
        ),
        (
            "<C bind:value={() => v, async (nv) => { await p; }} />",
            Some(("experimental_async", (40, 47))),
        ),
    ]);
}

#[test]
fn an_event_attribute_is_an_expression() {
    assert_outcomes(&[
        ("<button onclick=\"{h}\">x</button>", None),
        ("<button on>x</button>", None),
        ("<C onclick=\"h\" />", None),
        (
            "<button onclick>x</button>",
            Some(("attribute_invalid_event_handler", (8, 15))),
        ),
        (
            "<button onclick=\"before {handler}\">click</button>",
            Some(("attribute_invalid_event_handler", (8, 34))),
        ),
        (
            "<svelte:element this=\"div\" onclick=\"h\"></svelte:element>",
            Some(("attribute_invalid_event_handler", (27, 38))),
        ),
    ]);
}

#[test]
fn an_element_attribute_has_a_valid_name() {
    assert_outcomes(&[
        ("<svelte:element this=\"div\" a.b></svelte:element>", None),
        ("<C 1a />", None),
        (
            "<p 3aa=\"abc\">Test</p>",
            Some(("attribute_invalid_name", (3, 12))),
        ),
        ("<p -a>Test</p>", Some(("attribute_invalid_name", (3, 5)))),
        (
            "<p a;=\"abc\">Test</p>",
            Some(("attribute_invalid_name", (3, 11))),
        ),
        ("<p }>Test</p>", Some(("attribute_invalid_name", (3, 4)))),
        (
            "<input bind:value + 1 />",
            Some(("attribute_invalid_name", (18, 19))),
        ),
        (
            "<button onclick 1a>x</button>",
            Some(("attribute_invalid_event_handler", (8, 15))),
        ),
    ]);
}

#[test]
fn an_attribute_value_of_several_parts_is_quoted() {
    assert_outcomes(&[
        ("<p title=\"a{b}\" data-x={c}>ok</p>", None),
        ("<textarea>a {b} c</textarea>", None),
        (
            "<p title=a{b}>ok</p>",
            Some(("attribute_unquoted_sequence", (3, 13))),
        ),
        (
            "<C a={1}} />",
            Some(("attribute_unquoted_sequence", (3, 9))),
        ),
    ]);
}

#[test]
fn arguments_stands_in_a_function() {
    assert_outcomes(&[
        (
            "<script>function f() { return () => arguments; }</script>",
            None,
        ),
        ("{(function () { return arguments; })()}", None),
        ("{arguments}", Some(("invalid_arguments_usage", (1, 10)))),
        (
            "<script>let a = arguments;</script>",
            Some(("invalid_arguments_usage", (16, 25))),
        ),
        (
            "<script>const f = () => arguments;</script>",
            Some(("invalid_arguments_usage", (24, 33))),
        ),
    ]);
}

#[test]
fn a_group_binding_takes_no_pair() {
    assert_outcomes(&[(
        "<input bind:group={() => v, (nv) => (v = nv)} />",
        Some(("bind_group_invalid_expression", (7, 45))),
    )]);
}

#[test]
fn an_event_handler_takes_the_modifiers_its_host_allows() {
    assert_outcomes(&[
        ("<div on:click|once|once></div>", None),
        ("<svelte:window on:click|foo />", None),
        ("<C on:click|once />", None),
        (
            "<div on:click| />",
            Some(("event_handler_invalid_modifier", (5, 14))),
        ),
        (
            "<div on:click|stopPropagation| />",
            Some(("event_handler_invalid_modifier", (5, 30))),
        ),
        (
            "<div on:click|global />",
            Some(("event_handler_invalid_modifier", (5, 20))),
        ),
        (
            "<div on:click|passive|preventDefault />",
            Some(("event_handler_invalid_modifier_combination", (5, 36))),
        ),
        (
            "<div on:click|foo|passive|preventDefault />",
            Some(("event_handler_invalid_modifier", (5, 40))),
        ),
        (
            "<div on:click|preventDefault|nonpassive|passive />",
            Some(("event_handler_invalid_modifier_combination", (5, 47))),
        ),
        (
            "<svelte:element this={\"a\"} on:click|foo />",
            Some(("event_handler_invalid_modifier", (27, 39))),
        ),
        (
            "<C on:click|once|once />",
            Some(("event_handler_invalid_component_modifier", (3, 21))),
        ),
        (
            "<C on:click| />",
            Some(("event_handler_invalid_component_modifier", (3, 12))),
        ),
        (
            "<svelte:component this={C} on:click|self />",
            Some(("event_handler_invalid_component_modifier", (27, 40))),
        ),
        (
            "<C use:a on:click|self />",
            Some(("component_invalid_directive", (3, 8))),
        ),
    ]);
}

#[test]
fn a_slot_takes_attributes_spreads_and_lets() {
    assert_outcomes(&[
        ("<slot {...p} />", None),
        (
            "<slot on:click={h} />",
            Some(("slot_element_invalid_attribute", (6, 18))),
        ),
        (
            "<slot {@attach a} />",
            Some(("slot_element_invalid_attribute", (6, 17))),
        ),
        (
            "<slot class:x />",
            Some(("slot_element_invalid_attribute", (6, 13))),
        ),
        (
            "<slot name={d} />",
            Some(("slot_element_invalid_name", (6, 14))),
        ),
        (
            "<slot name />",
            Some(("slot_element_invalid_name", (6, 10))),
        ),
        (
            "<slot name=\"default\" />",
            Some(("slot_element_invalid_name_default", (6, 20))),
        ),
    ]);
}

#[test]
fn a_special_element_or_directive_raises_svelte_s_error() {
    assert_outcomes(&[
        (
            "<div>\n\t<svelte:element>foo</svelte:element>\n</div>\n",
            Some(("svelte_element_missing_this", (7, 7))),
        ),
        (
            "<div>\n\t<svelte:element this>foo</svelte:element>\n</div>\n",
            Some(("svelte_element_missing_this", (23, 27))),
        ),
        (
            concat!(
                "{#if foo}\n\t<svelte:self let:x></svelte:self>\n{/if}\n",
                "<Component let:x></Component>\n<div let:x></div>\n",
                "<svelte:window let:x></svelte:window>\n",
            ),
            Some(("let_directive_invalid_placement", (114, 119))),
        ),
        (
            concat!(
                "{#snippet test(group)}\n",
                "\t<input type=\"radio\" bind:group={group.name} />\n{/snippet}\n",
            ),
            Some(("bind_group_invalid_snippet_parameter", (44, 67))),
        ),
    ]);
}
