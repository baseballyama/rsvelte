//! `rsvelte typecheck` of a `<slot>` prop that reads a name the template declares, which
//! svelte2tsx unpacks to the value the name comes from.

use crate::typecheck::Native;
use crate::typecheck_events::{check, slot_deprecated};

/// The components of the first test: one per kind of name, and the consumer.
const NAMES: &[(&str, &str)] = &[
    (
        "src/Each.svelte",
        "<script lang=\"ts\">\n\
        \tlet { items }: { items: number[] } = $props();\n\
        </script>\n\
        {#each items as item, index}<slot {item} {index} list={[item]} obj={{ item }} \
        />{/each}\n",
    ),
    (
        "src/Keyed.svelte",
        "<script lang=\"ts\">\n\
        \tlet { items }: { items: number[] } = $props();\n\
        </script>\n\
        {#each items as item, i (item)}<slot {item} {i} />{/each}\n",
    ),
    (
        "src/Destructured.svelte",
        "<script lang=\"ts\">\n\
        \tlet { rows }: { rows: { a: number; b: string }[] } = $props();\n\
        </script>\n\
        {#each rows as { a, b: [c] }}<slot {a} {c} />{/each}\n",
    ),
    (
        "src/Nested.svelte",
        "<script lang=\"ts\">\n\
        \tlet { rows }: { rows: number[][] } = $props();\n\
        </script>\n\
        {#each rows as row}{#each row as cell}<slot {row} {cell} />{/each}{/each}\n",
    ),
    (
        "src/Await.svelte",
        "<script lang=\"ts\">\n\
        \tlet { load }: { load: Promise<number> } = $props();\n\
        </script>\n\
        {#await load then loaded}<slot {loaded} />{:catch err}<slot name=\"failed\" {err} \
        />{/await}\n",
    ),
    (
        "src/Const.svelte",
        "<script lang=\"ts\">\n\
        \tlet { items }: { items: number[] } = $props();\n\
        </script>\n\
        {#each items as item}{@const d = item}<slot {d} e={d} />{/each}\n",
    ),
    (
        "src/Shadow.svelte",
        "<script lang=\"ts\">\n\
        \tlet { items }: { items: number[] } = $props();\n\
        \tlet index = 'text';\n\
        </script>\n\
        {#each items as item, index}<slot {index} />{/each}\n",
    ),
    (
        "src/Inner.svelte",
        "<script lang=\"ts\">\n\
        \tlet v = 1;\n\
        </script>\n\
        <slot {v} /><slot name=\"named\" w={'s'} />\n",
    ),
    (
        "src/Forward.svelte",
        "<script lang=\"ts\">\n\
        \timport Inner from './Inner.svelte';\n\
        </script>\n\
        <Inner let:v><slot {v} /><div slot=\"named\" let:w><slot name=\"n\" {w} \
        /></div></Inner>\n",
    ),
    (
        "src/App.svelte",
        "<script lang=\"ts\">\n\
        \timport Each from './Each.svelte';\n\
        \timport Keyed from './Keyed.svelte';\n\
        \timport Destructured from './Destructured.svelte';\n\
        \timport Nested from './Nested.svelte';\n\
        \timport Await from './Await.svelte';\n\
        \timport Const from './Const.svelte';\n\
        \timport Shadow from './Shadow.svelte';\n\
        \timport Forward from './Forward.svelte';\n\
        </script>\n\
        <Each items={[1]} let:item let:index let:list \
        let:obj>{item.foo}{index.foo}{list.foo}{obj.foo}</Each>\n\
        <Keyed items={[1]} let:item let:i>{item.foo}{i.foo}</Keyed>\n\
        <Destructured rows={[]} let:a let:c>{a.foo}{c.foo}</Destructured>\n\
        <Nested rows={[]} let:row let:cell>{row.foo}{cell.foo}</Nested>\n\
        <Await load={Promise.resolve(1)} let:loaded>{loaded.foo}<svelte:fragment \
        slot=\"failed\" let:err>{err.foo}</svelte:fragment></Await>\n\
        <Const items={[1]} let:d let:e>{d.foo}{e.foo}</Const>\n\
        <Shadow items={[1]} let:index>{index.foo}</Shadow>\n\
        <Forward let:v>{v.foo}<svelte:fragment slot=\"n\" \
        let:w>{w.foo}</svelte:fragment></Forward>\n",
    ),
];

/// An `{#each}` item, an `{:then}` value and a component's `let:` type the prop, destructured
/// or nested; an index, an error and a `{@const}` are any, unless a script name of that name is
/// what svelte2tsx's copy reads. svelte-check 4.7.8 reports these lines, warnings first.
#[test]
fn typecheck_types_a_slot_prop_by_the_template_name_it_reads() {
    let report = check(NAMES);
    let deprecated: String = [
        "Each.svelte(4,29)",
        "Keyed.svelte(4,32)",
        "Destructured.svelte(4,30)",
    ]
    .into_iter()
    .chain([
        "Nested.svelte(4,39)",
        "Await.svelte(4,26)",
        "Await.svelte(4,55)",
    ])
    .map(|at| slot_deprecated(&format!("src/{at}")))
    .collect();
    assert_eq!(
        report,
        [
        deprecated,
            "src/Const.svelte(4,22): warning const_tag_deprecated: `{@const ...}` is deprecated in \
             runes mode. Use declaration tags with `$derived` instead. You can auto-migrate with \
             `npx sv migrate const`\n\
             https://svelte.dev/e/const_tag_deprecated\n"
                .native(),
            slot_deprecated("src/Const.svelte(4,39)"),
            slot_deprecated("src/Shadow.svelte(5,29)"),
            slot_deprecated("src/Inner.svelte(4,1)"),
            slot_deprecated("src/Inner.svelte(4,13)"),
            "src/Forward.svelte(4,8): warning let_directive_deprecated: `let:` directives are \
             deprecated. Use snippet parameters instead\n\
             https://svelte.dev/e/let_directive_deprecated\n"
                .native(),
            slot_deprecated("src/Forward.svelte(4,14)"),
            "src/Forward.svelte(4,44): warning let_directive_deprecated: `let:` directives are \
             deprecated. Use snippet parameters instead\n\
             https://svelte.dev/e/let_directive_deprecated\n"
                .native(),
            slot_deprecated("src/Forward.svelte(4,50)"),
            "src/App.svelte(11,19): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(12,20): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(13,25): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(14,19): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(15,34): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(15,57): warning svelte_fragment_deprecated: `<svelte:fragment>` is \
         deprecated. Use a `{#snippet ...}` block instead\n\
         https://svelte.dev/e/svelte_fragment_deprecated\n\
         src/App.svelte(16,20): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(17,21): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(18,10): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(18,23): warning svelte_fragment_deprecated: `<svelte:fragment>` is \
         deprecated. Use a `{#snippet ...}` block instead\n\
         https://svelte.dev/e/svelte_fragment_deprecated\n\
         src/App.svelte(11,61): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(11,82): error TS2339: Property 'foo' does not exist on type 'number[]'.\n\
         src/App.svelte(11,91): error TS2339: Property 'foo' does not exist on type '{ item: \
         number; }'.\n\
         src/App.svelte(12,41): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(13,40): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(13,47): error TS2339: Property 'foo' does not exist on type 'string'.\n\
         src/App.svelte(14,41): error TS2339: Property 'foo' does not exist on type 'number[]'.\n\
         src/App.svelte(14,51): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(15,53): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(17,38): error TS2339: Property 'foo' does not exist on type 'string'.\n\
         src/App.svelte(18,19): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(18,58): error TS2339: Property 'foo' does not exist on type 'string'.\n\
         \nFound 12 errors in 1 file.\n"
                .native(),
        ]
        .concat(),
    );
}

/// svelte2tsx's scope of a block's names lasts to the block's end: its `{:else}` and pending
/// branch read them too. svelte-check 4.7.8 reports these lines, and none outside them.
#[test]
fn typecheck_reads_a_block_name_in_the_blocks_other_branches() {
    let report = check(&[
        (
            "src/Fallback.svelte",
            "<script lang=\"ts\">\n\
            \tlet { items, p }: { items: number[]; p: Promise<number> } = $props();\n\
            </script>\n\
            {#each items as item}<span></span>{:else}<slot {item} />{/each}\n\
            {#await p}<slot name=\"pending\" {v} />{:then v}{v}{/await}\n",
        ),
        (
            "src/App.svelte",
            "<script lang=\"ts\">\n\
            \timport Fallback from './Fallback.svelte';\n\
            </script>\n\
            <Fallback items={[1]} p={Promise.resolve(1)} let:item>{item.foo}<svelte:fragment \
            slot=\"pending\" let:v>{v.foo}</svelte:fragment></Fallback>\n",
        ),
    ]);
    assert_eq!(
        report,
        [
            slot_deprecated("src/Fallback.svelte(4,42)"),
            slot_deprecated("src/Fallback.svelte(5,11)"),
            "src/Fallback.svelte(4,49): error TS2552: Cannot find name 'item'. Did you mean \
             'items'?\n\
         src/Fallback.svelte(5,33): error TS18004: No value exists in scope for the shorthand \
         property 'v'. Either declare one or provide an initializer.\n\
         src/App.svelte(4,46): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(4,65): warning svelte_fragment_deprecated: `<svelte:fragment>` is \
         deprecated. Use a `{#snippet ...}` block instead\n\
         https://svelte.dev/e/svelte_fragment_deprecated\n\
         src/App.svelte(4,61): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(4,106): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         \nFound 4 errors in 2 files.\n"
                .native(),
        ]
        .concat(),
    );
}

/// A `let:` value a component forwards from a generic one is typed for the generics' constraints,
/// as svelte2tsx's instance of the generic component infers them. svelte-check 4.7.8 reports
/// these lines, warnings first.
#[test]
fn typecheck_types_a_value_forwarded_from_a_generic_component_by_its_constraint() {
    let report = check(&[
        (
            "src/Generic.svelte",
            "<script lang=\"ts\" generics=\"T\">\n\tlet { v }: { v: T } = $props();\n</script>\n\
            <slot val={v} />\n",
        ),
        (
            "src/Bounded.svelte",
            "<script lang=\"ts\" generics=\"T extends string\">\n\
            \tlet { v }: { v: T } = $props();\n</script>\n<slot val={v} />\n",
        ),
        (
            "src/Forward.svelte",
            "<script lang=\"ts\">\n\timport Generic from \"./Generic.svelte\";\n\
            \timport Bounded from \"./Bounded.svelte\";\n</script>\n\
            <Generic v=\"s\" let:val><slot x={val} /></Generic>\n\
            <Bounded v=\"s\" let:val><slot name=\"b\" y={val} /></Bounded>\n",
        ),
        (
            "src/App.svelte",
            "<script lang=\"ts\">\n\timport Forward from \"./Forward.svelte\";\n</script>\n\
            <Forward let:x>{x.foo}<svelte:fragment slot=\"b\" let:y>{y.foo}</svelte:fragment>\
            </Forward>\n",
        ),
    ]);
    assert_eq!(
        report,
        [
            slot_deprecated("src/Generic.svelte(4,1)"),
            slot_deprecated("src/Bounded.svelte(4,1)"),
            "src/Forward.svelte(5,16): warning let_directive_deprecated: `let:` directives are \
             deprecated. Use snippet parameters instead\n\
             https://svelte.dev/e/let_directive_deprecated\n"
                .native(),
            slot_deprecated("src/Forward.svelte(5,24)"),
            "src/Forward.svelte(6,16): warning let_directive_deprecated: `let:` directives are \
             deprecated. Use snippet parameters instead\n\
             https://svelte.dev/e/let_directive_deprecated\n"
                .native(),
            slot_deprecated("src/Forward.svelte(6,24)"),
            "src/App.svelte(4,10): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(4,23): warning svelte_fragment_deprecated: `<svelte:fragment>` is \
         deprecated. Use a `{#snippet ...}` block instead\n\
         https://svelte.dev/e/svelte_fragment_deprecated\n\
         src/App.svelte(4,17): error TS18046: 'x' is of type 'unknown'.\n\
         src/App.svelte(4,58): error TS2339: Property 'foo' does not exist on type 'string'.\n\
         \nFound 2 errors in 1 file.\n"
                .native(),
        ]
        .concat(),
    );
}
