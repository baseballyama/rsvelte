use rsvelte_svelte_syntax::syntax_tree::Component;

use super::{FoldingKind, FoldingRange, code_folding_ranges, folding_ranges};

type Folded = Vec<(u32, u32, Option<FoldingKind>)>;

fn folded(text: &str) -> Folded {
    folds(text, folding_ranges)
}

fn code_folded(text: &str) -> Folded {
    folds(text, code_folding_ranges)
}

fn folds(text: &str, find: fn(&Component, &str) -> Vec<FoldingRange>) -> Folded {
    let component = rsvelte_svelte_syntax::parse::parse_for_editor(text).expect("parses");
    (find(&component, text).into_iter())
        .map(
            |FoldingRange {
                 start_line,
                 end_line,
                 kind,
             }| (start_line, end_line, kind),
        )
        .collect()
}

const COMMENT: Option<FoldingKind> = Some(FoldingKind::Comment);
const REGION: Option<FoldingKind> = Some(FoldingKind::Region);

// Each expectation is what svelte-language-server 0.18.6 answers an editor that folds lines.

#[test]
fn an_element_folds_after_the_elements_in_it_and_up_to_its_end_tag_line() {
    let text = "<div>\n\t<span>\n\t\ta\n\t</span>\n</div>\n";
    assert_eq!(folded(text), [(1, 2, None), (0, 3, None)]);
}

#[test]
fn scripts_styles_and_comments_fold_where_they_are() {
    let text = "<script>\n\tlet a = 1;\n</script>\n\n<!--\n\tnote\n-->\n<p>\n\t{a}\n</p>\n\n\
                <style>\n\tp { color: red; }\n</style>\n";
    assert_eq!(
        folded(text),
        [(0, 1, None), (4, 6, COMMENT), (7, 8, None), (11, 12, None)]
    );
}

#[test]
fn of_two_ranges_on_one_line_the_inner_one_is_kept() {
    assert_eq!(
        folded("<div><span>\n\ta\n</span>\n</div>\n"),
        [(0, 1, None)]
    );
}

#[test]
fn a_region_folds_to_its_end() {
    let text = "<!-- #region one -->\n<div>\n\ta\n</div>\n<!-- #endregion -->\n";
    assert_eq!(folded(text), [(1, 2, None), (0, 4, REGION)]);
}

#[test]
fn the_elements_in_blocks_fold_as_the_elements_around_them() {
    let text = "{#if a}\n\t<ul>\n\t\t<li>\n\t\t\tx\n\t\t</li>\n\t</ul>\n\
                {:else}\n\t<p>\n\t\ty\n\t</p>\n{/if}\n";
    assert_eq!(folded(text), [(2, 3, None), (1, 4, None), (7, 8, None)]);
}

#[test]
fn a_region_left_open_in_an_element_ends_with_it() {
    let text = "<div>\n<!-- #region -->\n<p>\n\tx\n</p>\n</div>\n<!-- #endregion -->\n";
    assert_eq!(folded(text), [(2, 3, None), (0, 4, None)]);
}

#[test]
fn a_self_closing_tag_folds_over_its_attributes() {
    let text = "<input\n\tvalue=\"a\"\n/>\n<Foo>\n\t<Bar\n\t\tb\n\t/>\n</Foo>\n";
    assert_eq!(folded(text), [(0, 1, None), (4, 5, None), (3, 6, None)]);
}

// The rest is what svelte-language-server 0.19.3 answers from TypeScript and for blocks, the
// longest range of those on one line.

#[test]
fn imports_functions_and_literals_fold_up_to_their_closing_bracket() {
    let text = "<script lang=\"ts\">\n\timport a from './a';\n\timport b from './b';\n\
                \n\tfunction f(\n\t\tp: number,\n\t): number {\n\t\treturn p;\n\t}\n\
                \tconst o = {\n\t\ta: [\n\t\t\t1,\n\t\t],\n\t};\n</script>\n";
    assert_eq!(
        code_folded(text),
        [
            (1, 2, Some(FoldingKind::Imports)),
            (4, 7, None),
            (9, 12, None),
            (10, 11, None),
        ]
    );
}

#[test]
fn statements_and_types_fold() {
    let text = "<script lang=\"ts\">\n\tif (a) {\n\t\tb();\n\t} else {\n\t\tc();\n\t}\n\
                \tswitch (d) {\n\t\tcase 1:\n\t\t\te();\n\t\t\tf();\n\t}\n\
                \tinterface I {\n\t\tg: 1;\n\t}\n</script>\n";
    assert_eq!(
        code_folded(text),
        [
            (1, 2, None),
            (3, 4, None),
            (6, 9, None),
            (7, 9, None),
            (11, 12, None),
        ]
    );
}

#[test]
fn comments_and_regions_of_a_script_fold() {
    let text = "<script>\n\t// one\n\t// two\n\tlet a = 1; // tail\n\tlet b = 2; // tail\n\
                \t/*\n\t note\n\t*/\n\t//#region r\n\tlet c = 3;\n\t//#endregion\n</script>\n";
    assert_eq!(
        code_folded(text),
        [(1, 2, COMMENT), (5, 7, COMMENT), (8, 10, REGION)]
    );
}

#[test]
fn each_branch_of_a_block_folds_up_to_the_next_tag() {
    let text = "{#if a}\n\tb\n{:else if c}\n\td\n{:else}\n\te\n{/if}\n\
                {#each f as g}\n\t{#key g}\n\t\th\n\t{/key}\n{:else}\n\ti\n{/each}\n\
                {#await j}\n\tk\n{:then l}\n\tm\n{:catch n}\n\to\n{/await}\n\
                {#snippet p()}\n\tq\n{/snippet}\n{#if a}b{/if}\n";
    let expected = [
        (0, 1),
        (2, 3),
        (4, 5),
        (7, 10),
        (8, 9),
        (11, 12),
        (14, 15),
        (16, 17),
        (18, 19),
        (21, 22),
    ];
    assert_eq!(
        code_folded(text),
        expected.map(|(start, end)| (start, end, None))
    );
}

#[test]
fn a_block_with_a_space_in_its_tags_folds() {
    assert_eq!(code_folded("{ #if a}\n\tb\n{ /if}\n"), [(0, 1, None)]);
}

#[test]
fn the_code_in_the_markup_folds() {
    let text = "<button\n\tonclick={() => {\n\t\ta();\n\t}}\n>\n\tb\n</button>\n";
    assert_eq!(code_folded(text), [(1, 2, None)]);
}
