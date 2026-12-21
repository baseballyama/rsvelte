//! `rsvelte typecheck` of a component's slots, as svelte2tsx types them for `let:`.

use crate::typecheck::Native;
use crate::typecheck_events::{check, slot_deprecated};

/// A generic component's slot props are of the generics its props infer, as a component's
/// without generics are. svelte-check 4.7.8 reports these lines, warnings first.
#[test]
fn typecheck_types_the_slot_props_of_a_generic_component() {
    let slot = |generics: &str, value: &str| {
        format!(
            "<script lang=\"ts\"{generics}>\n\tlet {{ value }}: {{ value: {value} }} = \
             $props();\n</script>\n<slot item={{value}} />\n"
        )
    };
    let generic = slot(" generics=\"T\"", "T");
    let plain = slot("", "number");
    let app = "<script lang=\"ts\">\n\timport GenericSlot from './GenericSlot.svelte';\n\
        \timport PlainSlot from './PlainSlot.svelte';\n</script>\n\
        <GenericSlot value={1} let:item>{item.foo}</GenericSlot>\n\
        <GenericSlot value=\"x\" let:item>{item.toFixed()}</GenericSlot>\n\
        <GenericSlot value={1} let:other>{other}</GenericSlot>\n\
        <PlainSlot value={1} let:item>{item.foo}</PlainSlot>\n";
    let report = check(&[
        ("src/GenericSlot.svelte", &generic),
        ("src/PlainSlot.svelte", &plain),
        ("src/App.svelte", app),
    ]);
    assert_eq!(
        report,
        [
            slot_deprecated("src/GenericSlot.svelte(4,1)"),
            slot_deprecated("src/PlainSlot.svelte(4,1)"),
            "src/App.svelte(5,24): warning let_directive_deprecated: `let:` directives are \
         deprecated. Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(6,24): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(7,24): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(8,22): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(5,39): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         src/App.svelte(6,39): error TS2551: Property 'toFixed' does not exist on type 'string'. \
         Did you mean 'fixed'?\n\
         src/App.svelte(7,28): error TS2339: Property 'other' does not exist on type '{ item: \
         number; }'.\n\
         src/App.svelte(8,37): error TS2339: Property 'foo' does not exist on type 'number'.\n\
         \nFound 4 errors in 1 file.\n"
                .native(),
        ]
        .concat()
    );
}

/// A runes component declares no slots: svelte2tsx reads its `$$slot_def` as `unknown`, and the
/// `children` the content passes moves past the `let:` it removes. svelte-check 4.7.8 reports
/// these lines.
#[test]
fn typecheck_reports_a_let_of_a_component_without_slots() {
    let leaf = "<script lang=\"ts\">\n\tlet { label = $bindable() }: { label: string } = \
                $props();\n</script>\n<p>{label}</p>\n";
    let user = |line: &str| {
        format!("<script lang=\"ts\">\n\timport Leaf from \"./Leaf.svelte\";\n</script>\n{line}\n")
    };
    let report = check(&[
        ("src/Leaf.svelte", leaf),
        ("src/L1.svelte", &user("<Leaf label=\"x\" let:x>{x}</Leaf>")),
        ("src/L2.svelte", &user("<Leaf label=\"x\" let:x />")),
        (
            "src/L3.svelte",
            &user("<Leaf label=\"x\"><div slot=\"s\" let:y>{y}</div></Leaf>"),
        ),
        (
            "src/L4.svelte",
            &user("<div><Leaf label=\"x\"   let:x={y}   >{y}</Leaf></div>"),
        ),
    ]);
    let children = "error TS2353: Object literal may only specify known properties, and \
                    'children' does not exist in type '$$ComponentProps'.";
    let unknown = |name: &str| format!("error TS18046: '{name}.$$slot_def' is of type 'unknown'.");
    let deprecated = "warning let_directive_deprecated: `let:` directives are deprecated. Use \
                      snippet parameters instead\nhttps://svelte.dev/e/let_directive_deprecated";
    assert_eq!(
        report,
        format!(
            "src/L1.svelte(4,17): {deprecated}\n\
             src/L1.svelte(4,16): {children}\n\
             src/L1.svelte(4,21): {}\n\
             src/L2.svelte(4,17): {deprecated}\n\
             src/L2.svelte(4,22): {}\n\
             src/L3.svelte(4,31): {deprecated}\n\
             src/L3.svelte(4,35): {}\n\
             src/L4.svelte(4,24): {deprecated}\n\
             src/L4.svelte(4,34): {children}\n\
             src/L4.svelte(4,32): {}\n\
             \nFound 6 errors in 4 files.\n",
            unknown("$$_faeL0"),
            unknown("$$_faeL0"),
            unknown("$$_faeL0"),
            unknown("$$_faeL1"),
        )
        .native()
    );
}

/// svelte2tsx reads `$$slot_def[name]` for every child that names the slot it fills, through any
/// blocks, with or without a `let:`, so an unknown name is reported at the start of its tag.
/// svelte-check 4.7.8 reports these lines, and the `slot` inside `{#await}` as misplaced.
#[test]
fn typecheck_reports_an_unknown_slot_name_of_every_filler() {
    let parent = "<script lang=\"ts\">\n\tlet { value }: { value: number } = $props();\n\
                  </script>\n<slot name=\"item\" item={value} />\n<slot />\n";
    let leaf = "<script lang=\"ts\">\n\tlet { label }: { label: string } = $props();\n\
                </script>\n<p>{label}</p>\n";
    let app = "<script lang=\"ts\">\n\timport Parent from \"./Parent.svelte\";\n\
               \timport Leaf from \"./Leaf.svelte\";\n</script>\n\
               <Parent value={1}><div slot=\"nope\"></div></Parent>\n\
               <Parent value={1}><Leaf slot=\"nope\" label=\"a\"></Leaf></Parent>\n\
               <Parent value={1}><svelte:fragment slot=\"nope\" /></Parent>\n\
               <Parent value={1}><div slot=\"item\"></div></Parent>\n\
               <Leaf label=\"x\"><div slot=\"s\"></div></Leaf>\n\
               <Parent value={1}>{#await Promise.resolve(1) then n}<div slot=\"nope\"></div>\
               {/await}</Parent>\n\
               <Parent value={1}><Leaf label=\"a\" slot=\"nope\" /* c */>t</Leaf></Parent>\n\
               <Parent value={1}><Leaf label=\"a\" slot=\"\">t</Leaf></Parent>\n";
    let report = check(&[
        ("src/Parent.svelte", parent),
        ("src/Leaf.svelte", leaf),
        ("src/App.svelte", app),
    ]);
    let slots = "{ item: { item: number; }; default: {}; }";
    let unknown = |slot: &str| {
        format!(
            "error TS7053: Element implicitly has an 'any' type because expression of type \
             '\"{slot}\"' can't be used to index type '{slots}'.\n  Property '{slot}' does not \
             exist on type '{slots}'."
        )
    };
    let children = "error TS2353: Object literal may only specify known properties, and \
                    'children' does not exist in type '$$ComponentProps'.";
    let (empty, unknown) = (unknown(""), unknown("nope"));
    assert_eq!(
        report,
        [
            slot_deprecated("src/Parent.svelte(4,1)"),
            slot_deprecated("src/Parent.svelte(5,1)"),
            format!(
                "src/App.svelte(10,58): error slot_attribute_invalid_placement: Element with a \
                 slot='...' attribute must be a child of a component or a descendant of a custom \
                 element\nhttps://svelte.dev/e/slot_attribute_invalid_placement\n\
                 src/App.svelte(5,19): {unknown}\n\
             src/App.svelte(6,19): {unknown}\n\
             src/App.svelte(7,19): {unknown}\n\
             src/App.svelte(9,17): error TS18046: '$$_faeL0.$$slot_def' is of type 'unknown'.\n\
             src/App.svelte(10,53): {unknown}\n\
             src/App.svelte(11,19): {unknown}\n\
             src/App.svelte(11,47): {children}\n\
             src/App.svelte(12,19): {empty}\n\
             src/App.svelte(12,35): {children}\n\
             \nFound 10 errors in 1 file.\n"
            )
            .native(),
        ]
        .concat()
    );
}

/// svelte2tsx copies a start tag's comments with the attribute beside them, reads the `this` of
/// `<svelte:component>` as no attribute, and counts a snippet's elements from its start.
/// svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_places_a_let_by_the_start_tag_svelte2tsx_moves() {
    let leaf = "<script lang=\"ts\">\n\tlet { label = $bindable() }: { label: string } = \
                $props();\n</script>\n<p>{label}</p>\n";
    let user = |line: &str| {
        format!("<script lang=\"ts\">\n\timport Leaf from \"./Leaf.svelte\";\n</script>\n{line}\n")
    };
    let report = check(&[
        ("src/Leaf.svelte", leaf),
        (
            "src/K1.svelte",
            &user("<Leaf label=\"x\" /* c */ let:x>{x}</Leaf>"),
        ),
        (
            "src/K2.svelte",
            &user("<Leaf label=\"x\" // c\n\tlet:x>{x}</Leaf>"),
        ),
        (
            "src/K3.svelte",
            &user("<svelte:component this={Leaf} label=\"x\" let:y>{y}</svelte:component>"),
        ),
        (
            "src/K4.svelte",
            &user(
                "<div>{#snippet s()}<Leaf label=\"x\" let:x>{x}</Leaf>{/snippet}{@render \
                 s()}</div>",
            ),
        ),
        (
            "src/K5.svelte",
            &user("<Leaf /* a */ label=\"x\">text</Leaf>"),
        ),
        (
            "src/K6.svelte",
            &user("<Leaf label=\"x\" /* c */>text</Leaf>"),
        ),
    ]);
    let children = "error TS2353: Object literal may only specify known properties, and \
                    'children' does not exist in type '$$ComponentProps'.";
    let unknown = |name: &str| format!("error TS18046: '{name}.$$slot_def' is of type 'unknown'.");
    let leaf = unknown("$$_faeL0");
    let component = unknown("$$_tnenopmoc_etlevs0");
    let deprecated = "warning let_directive_deprecated: `let:` directives are deprecated. Use \
                      snippet parameters instead\nhttps://svelte.dev/e/let_directive_deprecated";
    let dynamic = "warning svelte_component_deprecated: `<svelte:component>` is deprecated — \
                   components are dynamic by default in runes mode\n\
                   https://svelte.dev/e/svelte_component_deprecated";
    assert_eq!(
        report,
        format!(
            "src/K1.svelte(4,25): {deprecated}\n\
             src/K1.svelte(4,25): {children}\n\
             src/K1.svelte(4,29): {leaf}\n\
             src/K2.svelte(5,2): {deprecated}\n\
             src/K2.svelte(5,1): {children}\n\
             src/K2.svelte(5,6): {leaf}\n\
             src/K3.svelte(4,1): {dynamic}\n\
             src/K3.svelte(4,41): {deprecated}\n\
             src/K3.svelte(4,19): {children}\n\
             src/K3.svelte(4,45): {component}\n\
             src/K4.svelte(4,36): {deprecated}\n\
             src/K4.svelte(4,35): {children}\n\
             src/K4.svelte(4,40): {leaf}\n\
             src/K5.svelte(4,21): {children}\n\
             src/K6.svelte(4,16): {children}\n\
             \nFound 10 errors in 6 files.\n"
        )
        .native()
    );
}

/// svelte-check 4.7.8 drops this TS18046, see `DIVERGENCES.md` in the check crate.
#[test]
fn typecheck_reports_a_let_before_a_comment_that_ends_the_tag() {
    let leaf = "<script lang=\"ts\">\n\tlet { label }: { label: string } = $props();\n</script>\n\
                {label}\n";
    let user = "<script lang=\"ts\">\n\timport Leaf from \"./Leaf.svelte\";\n</script>\n\
                <Leaf label=\"x\" let:x /* t */>{x}</Leaf>\n";
    let report = check(&[("src/Leaf.svelte", leaf), ("src/App.svelte", user)]);
    assert_eq!(
        report,
        "src/App.svelte(4,17): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(4,16): error TS2353: Object literal may only specify known properties, and \
         'children' does not exist in type '$$ComponentProps'.\n\
         src/App.svelte(4,22): error TS18046: '$$_faeL0.$$slot_def' is of type 'unknown'.\n\
         \nFound 2 errors in 1 file.\n"
            .native()
    );
}

/// svelte2tsx's render function returns each slot's props again, a copy that maps nowhere, so
/// svelte-check reports a finding in a slot prop once, at the `<slot>`. svelte-check 4.7.8 reports
/// these lines, a file's warnings first.
#[test]
fn typecheck_reports_a_slot_prop_once() {
    let report = check(&[
        (
            "src/Named.svelte",
            "<script lang=\"ts\">\n\tlet { a }: { a: number } = $props();\n</script>\n\n\
             <slot name=\"x\" item={missing} />\n",
        ),
        (
            "src/Arithmetic.svelte",
            "<script lang=\"ts\">\n\tlet { n }: { n: number } = $props();\n</script>\n\n\
             <slot x={n * \"a\"} />\n",
        ),
        (
            "src/Keyed.svelte",
            "<script lang=\"ts\">\n\tlet { items }: { items: { id: number }[] } = $props();\n\
             </script>\n\n{#each items as item, i (item.id)}\n\
             \t<slot item={item.nope} index={i.toFixed(1).nope} />\n{/each}\n",
        ),
    ]);
    assert_eq!(
        report,
        [
            slot_deprecated("src/Arithmetic.svelte(5,1)"),
            "src/Arithmetic.svelte(5,14): error TS2363: The right-hand side of an arithmetic \
                operation must be of type 'any', 'number', 'bigint' or an enum type.\n"
                .native(),
            slot_deprecated("src/Keyed.svelte(6,2)"),
            "src/Keyed.svelte(6,19): error TS2339: Property 'nope' does not exist on type '{ \
                id: number; }'.\n\
                src/Keyed.svelte(6,45): error TS2339: Property 'nope' does not exist on type \
                'string'.\n"
                .native(),
            slot_deprecated("src/Named.svelte(5,1)"),
            "src/Named.svelte(5,22): error TS2304: Cannot find name 'missing'.\n\
                \nFound 4 errors in 3 files.\n"
                .native(),
        ]
        .concat()
    );
}

/// The return copies a `$bindable` prop's name, and a finding at that name in the script still
/// maps there and is reported. svelte-check 4.7.8 reports this line.
#[test]
fn typecheck_reports_a_finding_at_a_name_the_return_copies() {
    let report = check(&[(
        "src/Bound.svelte",
        "<script lang=\"ts\">\n\tlet { nope = $bindable() }: { a: number } = $props();\n\
         </script>\n\n{nope}\n",
    )]);
    assert_eq!(
        report,
        "src/Bound.svelte(2,8): error TS2339: Property 'nope' does not exist on type \
         '$$ComponentProps'.\n\
         \nFound 1 error in 1 file.\n"
            .native()
    );
}

/// A `let:` of a component without slots, forwarded through a slot: the copy of the slot's props
/// in the render function's return reports nothing. svelte-check 4.7.8 reports this line.
#[test]
fn typecheck_reports_a_forwarded_let_of_a_component_without_slots() {
    let leaf = "<script lang=\"ts\">\n\tlet { label }: { label: string } = $props();\n</script>\n\
                {label}\n";
    let user = "<script lang=\"ts\">\n\timport Leaf from \"./Leaf.svelte\";\n</script>\n\
                <Leaf label=\"x\" let:x><slot q={x} /></Leaf>\n";
    let report = check(&[("src/Leaf.svelte", leaf), ("src/App.svelte", user)]);
    assert_eq!(
        report,
        "src/App.svelte(4,17): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(4,23): warning slot_element_deprecated: Using `<slot>` to render parent \
         content is deprecated. Use `{@render ...}` tags instead\n\
         https://svelte.dev/e/slot_element_deprecated\n\
         src/App.svelte(4,21): error TS18046: '$$_faeL0.$$slot_def' is of type 'unknown'.\n\
         \nFound 1 error in 1 file.\n"
            .native()
    );
}

/// svelte2tsx steps by characters in a start tag, where the whitespace may be U+3000 or U+00A0.
/// svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_places_findings_by_characters_in_a_start_tag() {
    let leaf = "<script lang=\"ts\">\n\tlet { label }: { label: string } = $props();\n</script>\n\
                {label}\n";
    let user = |line: &str| {
        format!("<script lang=\"ts\">\n\timport Leaf from \"./Leaf.svelte\";\n</script>\n{line}\n")
    };
    let report = check(&[
        ("src/Leaf.svelte", leaf),
        ("src/S1.svelte", &user("<Leaf\u{3000}label=\"x\">t</Leaf>")),
        (
            "src/S2.svelte",
            &user("<Leaf\u{a0}label=\"x\"\u{3000}let:x>{x}</Leaf>"),
        ),
        (
            "src/S3.svelte",
            &user("<Leaf label=\"x\" let:x\u{3000}>{x}</Leaf>"),
        ),
        (
            "src/S4.svelte",
            &user(
                "<Leaf\u{3000}\u{3000}label=\"x\"\u{3000}\u{3000}let:x\u{3000}\u{3000}>{x}</Leaf>",
            ),
        ),
        ("src/S5.svelte", &user("<Leaf\u{3000}>t</Leaf>")),
        (
            "src/S6.svelte",
            &user("<Leaf /* \u{1d49c} */\u{3000}label=\"\u{1d49c}\" let:x>{x}</Leaf>"),
        ),
    ]);
    let children = "error TS2353: Object literal may only specify known properties, and \
                    'children' does not exist in type '$$ComponentProps'.";
    let unknown = "error TS18046: '$$_faeL0.$$slot_def' is of type 'unknown'.";
    let deprecated = "warning let_directive_deprecated: `let:` directives are deprecated. Use \
                      snippet parameters instead\nhttps://svelte.dev/e/let_directive_deprecated";
    assert_eq!(
        report,
        format!(
            "src/S1.svelte(4,13): {children}\n\
             src/S2.svelte(4,17): {deprecated}\n\
             src/S2.svelte(4,16): {children}\n\
             src/S2.svelte(4,21): {unknown}\n\
             src/S3.svelte(4,17): {deprecated}\n\
             src/S3.svelte(4,16): {children}\n\
             src/S3.svelte(4,22): {unknown}\n\
             src/S4.svelte(4,19): {deprecated}\n\
             src/S4.svelte(4,7): {children}\n\
             src/S4.svelte(4,24): {unknown}\n\
             src/S5.svelte(4,5): {children}\n\
             src/S6.svelte(4,27): {deprecated}\n\
             src/S6.svelte(4,26): {children}\n\
             src/S6.svelte(4,31): {unknown}\n\
             \nFound 10 errors in 6 files.\n"
        )
        .native()
    );
}

/// The `children` and `$$slot_def` findings of a start tag with CRLF, U+3000 or a name of several
/// bytes. svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_places_a_let_by_the_characters_of_the_start_tag() {
    let leaf = "<script lang=\"ts\">\n\tlet { label = $bindable() }: { label: string } = \
                $props();\n</script>\n<p>{label}</p>\n";
    let user = |name: &str, line: &str| {
        format!(
            "<script lang=\"ts\">\n\timport {name} from \"./{name}.svelte\";\n</script>\n{line}\n"
        )
    };
    let leaf_user = |line: &str| user("Leaf", line);
    let report = check(&[
        ("src/Leaf.svelte", leaf),
        ("src/Leé.svelte", leaf),
        (
            "src/C1.svelte",
            &leaf_user("<Leaf label=\"x\"\r\n>t</Leaf>"),
        ),
        (
            "src/C2.svelte",
            &leaf_user("<Leaf label=\"x\" let:x>{x}</Leaf>").replace('\n', "\r\n"),
        ),
        (
            "src/C3.svelte",
            &leaf_user("<Leaf label=\"x\"\r\nlet:x>{x}</Leaf>"),
        ),
        (
            "src/C4.svelte",
            &leaf_user("<Leaf label=\"x\" let:x\r\n>{x}</Leaf>"),
        ),
        (
            "src/C5.svelte",
            &leaf_user("<Leaf label=\"x\"   let:x={y}   >{y}</Leaf>").replace('\n', "\r\n"),
        ),
        (
            "src/U1.svelte",
            &leaf_user("<Leaf label=\"x\" let:x\u{3000}\u{3000}>{x}</Leaf>"),
        ),
        ("src/N1.svelte", &user("Leé", "<Leé>t</Leé>")),
    ]);
    let children = "error TS2353: Object literal may only specify known properties, and \
                    'children' does not exist in type '$$ComponentProps'.";
    let leaf = "error TS18046: '$$_faeL0.$$slot_def' is of type 'unknown'.";
    let deprecated = "warning let_directive_deprecated: `let:` directives are deprecated. Use \
                      snippet parameters instead\nhttps://svelte.dev/e/let_directive_deprecated";
    assert_eq!(
        report,
        format!(
            "src/C1.svelte(4,17): {children}\n\
             src/C2.svelte(4,17): {deprecated}\n\
             src/C2.svelte(4,16): {children}\n\
             src/C2.svelte(4,21): {leaf}\n\
             src/C3.svelte(5,1): {deprecated}\n\
             src/C3.svelte(4,16): {children}\n\
             src/C3.svelte(5,5): {leaf}\n\
             src/C4.svelte(4,17): {deprecated}\n\
             src/C4.svelte(4,16): {children}\n\
             src/C4.svelte(4,22): {leaf}\n\
             src/C5.svelte(4,19): {deprecated}\n\
             src/C5.svelte(4,29): {children}\n\
             src/C5.svelte(4,27): {leaf}\n\
             src/N1.svelte(4,4): {children}\n\
             src/U1.svelte(4,17): {deprecated}\n\
             src/U1.svelte(4,16): {children}\n\
             src/U1.svelte(4,22): {leaf}\n\
             \nFound 12 errors in 7 files.\n"
        )
        .native()
    );
}

/// svelte-check 4.7.8 reports this TS18046 at 4:22, inside the surrogate pair, see
/// `DIVERGENCES.md` in the check crate.
#[test]
fn typecheck_reports_a_let_whose_name_ends_in_an_astral_character_at_its_start() {
    let leaf = "<script lang=\"ts\">\n\tlet { label = $bindable() }: { label: string } = \
                $props();\n</script>\n<p>{label}</p>\n";
    let user = "<script lang=\"ts\">\n\timport Leaf from \"./Leaf.svelte\";\n</script>\n\
                <Leaf label=\"x\" let:\u{1d49c}>{\u{1d49c}}</Leaf>\n";
    let report = check(&[("src/Leaf.svelte", leaf), ("src/App.svelte", user)]);
    assert_eq!(
        report,
        "src/App.svelte(4,17): warning let_directive_deprecated: `let:` directives are deprecated. \
         Use snippet parameters instead\n\
         https://svelte.dev/e/let_directive_deprecated\n\
         src/App.svelte(4,16): error TS2353: Object literal may only specify known properties, and \
         'children' does not exist in type '$$ComponentProps'.\n\
         src/App.svelte(4,21): error TS18046: '$$_faeL0.$$slot_def' is of type 'unknown'.\n\
         \nFound 2 errors in 1 file.\n"
            .native()
    );
}

/// svelte2tsx makes the slot function that reads `$$Slots` between its ignore comments, so a
/// `$$Slots` declared inside a function, which the top level does not see, reports nothing. The
/// slot's name is outside them. svelte-check 4.7.8 reports this one line.
#[test]
fn typecheck_hides_what_the_slot_function_reads_of_a_nested_slots_interface() {
    let nested = |slot: &str| {
        format!(
            "<script lang=\"ts\">\n  function setup() {{\n    interface $$Slots {{\n      \
             default: {{}};\n    }}\n  }}\n</script>\n\n{slot}\n"
        )
    };
    let report = check(&[
        ("src/Nested.svelte", &nested("<slot name=\"named\" />")),
        ("src/NestedValid.svelte", &nested("<slot />")),
        (
            "src/TopLevel.svelte",
            "<script lang=\"ts\">\n  interface $$Slots {\n    default: {};\n  }\n</script>\n\n\
             <slot name=\"named\" />\n",
        ),
    ]);
    assert_eq!(
        report,
        [
            slot_deprecated("src/Nested.svelte(9,1)"),
            slot_deprecated("src/NestedValid.svelte(9,1)"),
            slot_deprecated("src/TopLevel.svelte(7,1)"),
            "src/TopLevel.svelte(7,13): error TS2345: Argument of type '\"named\"' is not \
             assignable to parameter of type '\"default\"'.\n\
             \nFound 1 error in 1 file.\n"
                .native(),
        ]
        .concat(),
    );
}

/// A slot that misses a required prop reports at its start tag. svelte-check 4.7.8 reports these
/// lines, with TypeScript 6's TS2345 where TypeScript 7 reports TS2741 (`DIVERGENCES.md`, "The
/// TypeScript 7 checker"). Without attributes, the props' braces map to `<slot` here, where
/// svelte-check reports `<slot/>`, `<slot></slot>` and `<slot>fallback</slot>` one character after
/// it, and `<slot  />`, `<slot name="named" />` and a named slot whose attribute is on the next
/// line six characters after it.
#[test]
fn typecheck_reports_a_missing_slot_prop_at_the_slot_tag() {
    let tags = [
        "<slot />",
        "<slot/>",
        "<slot></slot>",
        "<slot  />",
        "<slot name=\"named\" />",
        "<slot b={1} />",
        "<slot name=\"named\" b={1}></slot>",
        "<div><slot /></div>",
        "<slot>fallback</slot>",
        "<slot\n  name=\"named\"\n/>",
    ];
    let components: Vec<(String, String)> = (tags.iter().enumerate())
        .map(|(i, tag)| {
            (
                format!("src/V{:02}.svelte", i + 1),
                format!(
                    "<script lang=\"ts\">\n  type $$Slots = {{ default: {{ x: number }}; named: \
                     {{ x: number }} }};\n</script>\n{tag}\n"
                ),
            )
        })
        .collect();
    let files: Vec<(&str, &str)> = (components.iter())
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let missing = "error TS2741: Property 'x' is missing in type '{}' but required in type '{ x: \
                   number; }'.";
    let unknown = "error TS2353: Object literal may only specify known properties, and '\"b\"' \
                   does not exist in type '{ x: number; }'.";
    let slot = "warning slot_element_deprecated: Using `<slot>` to render parent content is \
                deprecated. Use `{@render ...}` tags instead\n\
                https://svelte.dev/e/slot_element_deprecated";
    assert_eq!(
        check(&files),
        format!(
            "src/V01.svelte(4,1): {slot}\nsrc/V01.svelte(4,1): {missing}\n\
             src/V02.svelte(4,1): {slot}\nsrc/V02.svelte(4,1): {missing}\n\
             src/V03.svelte(4,1): {slot}\nsrc/V03.svelte(4,1): {missing}\n\
             src/V04.svelte(4,1): {slot}\nsrc/V04.svelte(4,1): {missing}\n\
             src/V05.svelte(4,1): {slot}\nsrc/V05.svelte(4,1): {missing}\n\
             src/V06.svelte(4,1): {slot}\nsrc/V06.svelte(4,7): {unknown}\n\
             src/V07.svelte(4,1): {slot}\nsrc/V07.svelte(4,20): {unknown}\n\
             src/V08.svelte(4,6): {slot}\nsrc/V08.svelte(4,6): {missing}\n\
             src/V09.svelte(4,1): {slot}\nsrc/V09.svelte(4,1): {missing}\n\
             src/V10.svelte(4,1): {slot}\nsrc/V10.svelte(4,1): {missing}\n\
             \nFound 10 errors in 10 files.\n"
        )
        .native(),
    );
}

/// A missing prop of a component with slots is TS2322, which svelte-check reports at the tag
/// name's last character, where svelte2tsx maps the props. TS2741, of a component without slots,
/// it moves to the name's first character. svelte-check 4.7.8 reports these lines.
#[test]
fn typecheck_reports_a_missing_prop_where_svelte_check_moves_it() {
    let parent = "<script lang=\"ts\">\n\tlet { value }: { value: number } = $props();\n\
                  </script>\n<slot name=\"item\" item={value} />\n<slot />\n";
    let plain = "<script lang=\"ts\">\n\tlet { value }: { value: number } = $props();\n\
                 </script>\n{value}\n";
    let app = "<script lang=\"ts\">\n\timport Parent from \"./Parent.svelte\";\n\
               \timport Plain from \"./Plain.svelte\";\n</script>\n\
               <Parent />\n<Parent><div slot=\"item\"></div></Parent>\n<Plain />\n";
    let report = check(&[
        ("src/Parent.svelte", parent),
        ("src/Plain.svelte", plain),
        ("src/App.svelte", app),
    ]);
    let with_slots = "error TS2322: Type '{}' is not assignable to type \
                      '__sveltets_2_PropsWithChildren<$$ComponentProps, { item: { item: number; \
                      }; default: {}; }>'.\n  Property 'value' is missing in type '{}' but \
                      required in type '$$ComponentProps'.";
    assert_eq!(
        report,
        [
            slot_deprecated("src/Parent.svelte(4,1)"),
            slot_deprecated("src/Parent.svelte(5,1)"),
            format!(
                "src/App.svelte(6,14): warning slot_attribute_deprecated: Using the `slot` \
                 attribute to pass content to a component is deprecated. Use a `{{#snippet ...}}` \
                 block instead\n\
                 https://svelte.dev/e/slot_attribute_deprecated\n\
                 src/App.svelte(5,7): {with_slots}\n\
                 src/App.svelte(6,7): {with_slots}\n\
                 src/App.svelte(7,2): error TS2741: Property 'value' is missing in type '{{}}' \
                 but required in type '$$ComponentProps'.\n\
                 \nFound 3 errors in 1 file.\n"
            )
            .native(),
        ]
        .concat()
    );
}

/// An unknown slot name with a `let:` after it: svelte-check 4.7.8 reports TS7053 at 5:16, the
/// closing quote, and rsvelte at the last `let:`, as `DIVERGENCES.md` explains.
#[test]
fn typecheck_reports_an_unknown_slot_name_before_a_let_at_the_let() {
    let parent = "<script lang=\"ts\">\n\tlet { value }: { value: number } = $props();\n\
                  </script>\n<slot name=\"item\" item={value} />\n<slot />\n";
    let app = "<script lang=\"ts\">\n\timport Parent from \"./Parent.svelte\";\n</script>\n\
               <Parent value={1}>\n<div slot=\"nope\" let:item>{item}</div>\n</Parent>\n";
    let report = check(&[("src/Parent.svelte", parent), ("src/App.svelte", app)]);
    let slots = "{ item: { item: number; }; default: {}; }";
    assert_eq!(
        report,
        [
            slot_deprecated("src/Parent.svelte(4,1)"),
            slot_deprecated("src/Parent.svelte(5,1)"),
            format!(
                "src/App.svelte(5,18): warning let_directive_deprecated: `let:` directives are \
                 deprecated. Use snippet parameters instead\n\
                 https://svelte.dev/e/let_directive_deprecated\n\
                 src/App.svelte(5,25): error TS7053: Element implicitly has an 'any' type because \
                 expression of type '\"nope\"' can't be used to index type '{slots}'.\n  Property \
                 'nope' does not exist on type '{slots}'.\n\
                 \nFound 1 error in 1 file.\n"
            )
            .native(),
        ]
        .concat()
    );
}
