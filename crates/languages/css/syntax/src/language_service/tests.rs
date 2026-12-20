use super::*;

fn scanned(text: &str) -> Vec<(Kind, &str)> {
    let tokens = tokens(text, Span::new(0, text.len() as u32));
    (tokens.iter())
        .map(|token| (token.kind, token.span.text(text)))
        .collect()
}

#[test]
fn reads_names_numbers_and_units() {
    assert_eq!(
        scanned("-webkit-box --x 10px -1.5em 50% 1e3 .5 #fff u+0025"),
        [
            (Kind::Ident, "-webkit-box"),
            (Kind::Ident, "--x"),
            (Kind::Dimension, "10px"),
            (Kind::Dimension, "-1.5em"),
            (Kind::Percentage, "50%"),
            (Kind::Dimension, "1e3"),
            (Kind::Number, ".5"),
            (Kind::Hash, "#fff"),
            (Kind::Ident, "u"),
            (Kind::Number, "+0025"),
        ]
    );
}

#[test]
fn reads_functions_strings_and_urls() {
    assert_eq!(
        scanned("rgb(1,2) 'a\\'b' \"c\nd url( x.png ) url('y') !important"),
        [
            (Kind::Ident, "rgb"),
            (Kind::ParenL, "("),
            (Kind::Number, "1"),
            (Kind::Comma, ","),
            (Kind::Number, "2"),
            (Kind::ParenR, ")"),
            (Kind::String, "'a\\'b'"),
            (Kind::BadString, "\"c"),
            (Kind::Ident, "d"),
            (Kind::Ident, "url"),
            (Kind::ParenL, "("),
            (Kind::UnquotedString, "x.png"),
            (Kind::ParenR, ")"),
            (Kind::Ident, "url"),
            (Kind::ParenL, "("),
            (Kind::String, "'y'"),
            (Kind::ParenR, ")"),
            (Kind::Exclamation, "!"),
            (Kind::Ident, "important"),
        ]
    );
}

#[test]
fn skips_comments_and_reads_the_rest_as_characters() {
    assert_eq!(
        scanned("a/* b */c ~= / é"),
        [
            (Kind::Ident, "a"),
            (Kind::Ident, "c"),
            (Kind::Matcher, "~="),
            (Kind::Delim('/'), "/"),
            (Kind::Ident, "é"),
        ]
    );
}
