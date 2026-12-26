//! The formatter's parse records no token in a component without comments, and else each text and
//! each script as one token; it reads each script as TypeScript; the rest of the tree and every
//! other token are the compiler's and lint's. The compiler's parse records each text as one token,
//! which `Component::words` splits into the words lint reads.

use rsvelte_kernel::source::tokens::Tokens;
use rsvelte_svelte_syntax::parse::{
    parse, parse_for_formatter, parse_reading_scripts_as_typescript,
};
use rsvelte_svelte_syntax::syntax_tree::{Component, Script, TokenType};

/// Each with a comment in the template or in a tag, the only place the formatter reads tokens.
const SOURCES: &[&str] = &[
    "<p class=\"a  b c\" /* c */>one two\tthree</p>\n",
    "<script>let x = 1;</script>\n\n<div title=' lead {x} trail '> a {/* c */ x} b </div>\n",
    "<svg><path d=\"M 0 0 L 10 10 Z\" /></svg>\n{#if x /* c */}  {:else} y z {/if}\n",
    "<textarea> keep  this </textarea><p> </p><p>{x // c\n}</p>\n",
];

/// A script but its language, which the formatter's parse reads as `babel-ts` does.
fn script(s: &Script) -> String {
    let (span, attributes, content) = (s.span, &s.attributes, s.content);
    let (program, generics, holes) = (s.program, s.generics, &s.holes);
    format!("{span:?} {attributes:?} {content:?} {program:?} {generics:?} {holes:?}")
}

fn tree(c: &Component) -> String {
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        c.nodes,
        c.children,
        c.attributes,
        c.parts,
        c.modifiers,
        c.tag_comments,
        c.root,
        c.instance.as_ref().map(script),
        c.module.as_ref().map(script)
    )
}

const fn is_text(kind: TokenType) -> bool {
    matches!(kind, TokenType::Text | TokenType::AttributeText)
}

#[test]
fn the_formatter_reads_the_same_tree_with_each_text_whole() {
    for &source in SOURCES {
        let words = parse_reading_scripts_as_typescript(source).expect(source);
        let whole = parse_for_formatter(source).expect(source);
        assert_eq!(tree(&words), tree(&whole), "{source}");
        whole.tokens.check_lossless(source).expect(source);

        let mut split = words.tokens.iter().peekable();
        let mut merged = 0;
        let mut scripts = 0;
        for token in whole.tokens.iter() {
            if token.kind == TokenType::Script {
                // The script's tokens, comments and the whitespace between them.
                let mut at = token.span.start_offset;
                while let Some(piece) = split.next_if(|piece| {
                    piece.span.start_offset == at && piece.span.end_offset <= token.span.end_offset
                }) {
                    at = piece.span.end_offset;
                }
                assert_eq!(at, token.span.end_offset, "{source}: {token:?}");
                scripts += 1;
                continue;
            }
            if !is_text(token.kind) {
                assert_eq!(split.next(), Some(token), "{source}");
                continue;
            }
            // The words and whitespace that tile the text, in the same kind; an empty text is one
            // empty word.
            let mut at = token.span.start_offset;
            let mut pieces = 0;
            while let Some(word) = split.next_if(|word| {
                word.span.start_offset == at
                    && word.span.end_offset <= token.span.end_offset
                    && (word.kind == token.kind || word.kind == TokenType::Whitespace)
                    && (pieces == 0 || at < token.span.end_offset)
            }) {
                at = word.span.end_offset;
                pieces += 1;
            }
            assert_eq!(at, token.span.end_offset, "{source}: {token:?}");
            assert!(pieces >= 1, "{source}: {token:?}");
            merged += pieces - 1;
        }
        assert_eq!(split.next(), None, "{source}");
        assert!(merged > 0, "{source}: some text has more than one word");
        let read = [&whole.instance, &whole.module]
            .into_iter()
            .flatten()
            .count();
        assert_eq!(scripts, read, "{source}");
    }
}

#[test]
fn the_formatter_records_no_token_in_a_component_without_comments() {
    let source = "<script>let x = 1; // c\n</script>\n<p class=\"a b\">{x} two</p>\n";
    let words = parse_reading_scripts_as_typescript(source).expect(source);
    let formatted = parse_for_formatter(source).expect(source);
    assert_eq!(tree(&words), tree(&formatted));
    assert!(formatted.tokens.is_empty());
}

#[test]
fn the_compiler_reads_each_text_whole_and_words_splits_it_as_lint_reads_it() {
    for &source in SOURCES {
        let compiler = parse(source).expect(source);
        let lint = parse_reading_scripts_as_typescript(source).expect(source);
        assert_eq!(tree(&compiler), tree(&lint), "{source}");
        compiler.tokens.check_lossless(source).expect(source);
        let words = compiler.words(source);
        assert_eq!(
            words.iter().collect::<Vec<_>>(),
            lint.tokens.iter().collect::<Vec<_>>(),
            "{source}"
        );
        assert!(compiler.tokens.len() < words.len(), "{source}");
    }

    let source = "<p class=\"a b\">one two</p><p> </p>";
    let c = parse(source).expect("parses");
    let texts = |tokens: &Tokens<TokenType>| -> Vec<(TokenType, &str)> {
        (tokens.iter())
            .filter(|t| is_text(t.kind) || t.kind == TokenType::Whitespace)
            .map(|t| (t.kind, t.span.text(source)))
            .collect()
    };
    let (text, value, blank) = (
        TokenType::Text,
        TokenType::AttributeText,
        TokenType::Whitespace,
    );
    assert_eq!(
        texts(&c.tokens),
        [
            (blank, " "),
            (value, "a b"),
            (text, "one two"),
            (blank, " ")
        ]
    );
    assert_eq!(
        texts(&c.words(source)),
        [
            (blank, " "),
            (value, "a"),
            (blank, " "),
            (value, "b"),
            (text, "one"),
            (blank, " "),
            (text, "two"),
            (blank, " ")
        ]
    );
}
