use std::path::Path;

use tower_lsp_server::gen_lsp_types::Position;

use super::Typed;

const PAGE: &str = "src/routes/+page.ts";

/// `source` as the checker reads it, after `before`.
fn typed(source: &str, before: Option<&Typed>) -> Typed {
    Typed::read(Path::new(PAGE), source, before).expect("a type is inserted")
}

#[test]
fn a_position_in_the_source_comes_back_from_the_checkers_text() {
    let source = "export function load({ a }) { a; }\nexport const ssr = a;\nlet x;\n";
    let file = typed(source, None);
    let text = file.text();
    assert_ne!(text, source);
    for (line, (written, read)) in source.lines().zip(text.lines()).enumerate() {
        for (character, c) in written.char_indices() {
            let position = Position::new(line as u32, character as u32);
            let there = file.in_text(position);
            assert_eq!(file.in_source(there).0, position);
            // At an insertion, a position may stay with the text before it.
            if c.is_alphanumeric() {
                assert!(
                    read[there.character as usize..].starts_with(c),
                    "{position:?}"
                );
            }
        }
    }
}

#[test]
fn a_text_that_does_not_parse_keeps_the_types_of_the_one_before() {
    let before = typed("export function load({ a }) { a }\n", None);
    let source = "export function load({ a }) { a. }\n";
    let file = typed(source, Some(&before));
    assert_eq!(
        file.text(),
        "export function load({ a }: import('./$types.js').PageLoadEvent) { a. }\n"
    );
    // Without the place where the type went, none is left.
    let source = "export function lo( { a. }\n";
    assert!(Typed::read(Path::new(PAGE), source, Some(&before)).is_none());
}

#[test]
fn a_file_that_is_no_route_stays() {
    let source = "export function load({ a }) { a }\n";
    assert!(Typed::read(Path::new("src/lib/page.ts"), source, None).is_none());
}
