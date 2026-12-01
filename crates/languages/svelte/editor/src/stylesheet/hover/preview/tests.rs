use super::*;

/// The scanner reads an unquoted string to its first quote, bracket or space, and reads its
/// escapes, the whitespace after a code included.
#[test]
fn unescapes_as_the_scanner_reads_an_unquoted_string() {
    assert_eq!(unescape("a\\:b"), "a:b");
    assert_eq!(unescape("\\31 0"), "10");
    assert_eq!(unescape(":not(.a)"), ":not");
    assert_eq!(unescape("\"a b\""), "\"a b\"");
    assert_eq!(unescape("a\\\nb"), "a");
    assert_eq!(unescape("\\1F600"), "\u{f600}");
}

#[test]
fn removes_the_quotes_around_a_line() {
    assert_eq!(unquoted("\"a b\""), "a b");
    assert_eq!(unquoted("'a\""), "a");
    assert_eq!(unquoted("\"a\nb\""), "\"a\nb\"");
    assert_eq!(unquoted("\""), "\"");
}
