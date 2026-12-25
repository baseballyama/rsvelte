use rsvelte_kernel::source::positions::Span;

use super::{Scanner, TokenType};

fn scanned(text: &str) -> Vec<(TokenType, String)> {
    let mut scanner = Scanner::new(text, Span::new(0, text.len() as u32));
    std::iter::from_fn(|| {
        let token = scanner.scan();
        (token.kind != TokenType::Eof).then(|| (token.kind, scanner.text(&token).into_owned()))
    })
    .collect()
}

#[test]
fn reads_tokens_as_the_language_service() {
    let found =
        scanned("-webkit-box --x 10px -1.5em 50% 1e3 .5 #fff u+0025 <!-- --> @charset @x 2fr 3S");
    let kinds: Vec<TokenType> = found.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            TokenType::Ident,
            TokenType::Ident,
            TokenType::Length,
            TokenType::Ems,
            TokenType::Percentage,
            TokenType::Dimension,
            TokenType::Num,
            TokenType::Hash,
            TokenType::Ident,
            TokenType::Num,
            TokenType::Cdo,
            TokenType::Cdc,
            TokenType::Charset,
            TokenType::AtKeyword,
            TokenType::Percentage,
            TokenType::Time,
        ]
    );
}

#[test]
fn reads_escapes_into_the_text() {
    assert_eq!(
        scanned("\\63olor 'a\\'b' \"c"),
        [
            (TokenType::Ident, "color".to_owned()),
            (TokenType::String, "'a'b'".to_owned()),
            (TokenType::BadString, "\"c".to_owned()),
        ]
    );
}
