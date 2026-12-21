//! `rsvelte typecheck` of a `let:` and its slot's findings, placed by the characters of the start
//! tag as svelte2tsx steps through them.

use crate::typecheck::Native;
use crate::typecheck_events::check;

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
