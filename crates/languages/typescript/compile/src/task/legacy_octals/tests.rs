use super::{first_escape, may_hold_one};

#[test]
fn an_escape_is_read_as_tsc_scans_it() {
    // TypeScript 6.0.3's `transpileModule`, on the string's text with its quotes.
    let octal = |syntax: &str| {
        format!("Octal escape sequences are not allowed. Use the syntax '{syntax}'.")
    };
    for (raw, expected) in [
        (r#""\01""#, Some((octal(r"\x01"), 1, 3))),
        (r#""\00""#, Some((octal(r"\x00"), 1, 3))),
        (r#""\08""#, Some((octal(r"\x00"), 1, 2))),
        (r#""\377""#, Some((octal(r"\xff"), 1, 4))),
        (r#""\477""#, Some((octal(r"\x27"), 1, 3))),
        (r#""\1\8""#, Some((octal(r"\x01"), 1, 2))),
        (
            r"'\9'",
            Some((r"Escape sequence '\9' is not allowed.".to_owned(), 1, 2)),
        ),
        (r#""a\\01""#, None),
        (r#""\0""#, None),
        (r#""\x01""#, None),
    ] {
        assert_eq!(first_escape(raw.as_bytes()), expected, "{raw}");
    }
}

#[test]
fn the_scan_lets_through_every_legacy_octal() {
    for text in ["010", "a = 08", "\"\\1\"", "'\\8'", "x(00)", "[...010]"] {
        assert!(may_hold_one(text.as_bytes()), "{text}");
    }
    for text in ["100", "x10", "a_01", "$0", "0x10", "1e05", "\"\\n\"", "0.5"] {
        assert!(!may_hold_one(text.as_bytes()), "{text}");
    }
}
