//! The legacy octal numbers and escapes that TypeScript's scanner refuses.

use super::task;

#[test]
fn compilation_stops_at_a_legacy_octal_as_tsc_does() {
    // TypeScript 6.0.3's `transpileModule` reports each, with the same message and span.
    for (source, message, start, end) in [
        (
            "let a = 010;",
            "Octal literals are not allowed. Use the syntax '0o10'.",
            8,
            11,
        ),
        (
            "let a = 00;",
            "Octal literals are not allowed. Use the syntax '0o0'.",
            8,
            10,
        ),
        (
            "let a = 08;",
            "Decimals with leading zeros are not allowed.",
            8,
            10,
        ),
        (
            "let a = 09.5;",
            "Decimals with leading zeros are not allowed.",
            8,
            12,
        ),
        (
            "let a = \"\\01\";",
            "Octal escape sequences are not allowed. Use the syntax '\\x01'.",
            9,
            12,
        ),
        (
            "let a = \"\\8\";",
            "Escape sequence '\\8' is not allowed.",
            9,
            11,
        ),
        (
            "type T = \"\\01\";",
            "Octal escape sequences are not allowed. Use the syntax '\\x01'.",
            10,
            13,
        ),
        // The first in the file, whatever node holds it.
        (
            "let a = 0.5 + 010 + \"\\1\";",
            "Octal literals are not allowed. Use the syntax '0o10'.",
            14,
            17,
        ),
    ] {
        assert_stops(source, message, (start, end));
    }
    // Neither these nor a tagged template's escapes.
    for source in [
        "let a = 0;",
        "let a = \"\\0\";",
        "let a = 0.5;",
        "let a = tag`\\01`;",
    ] {
        let output = task(source, "ts.compile/default");
        assert!(
            output.diagnostics.is_empty(),
            "{source}: {:?}",
            output.diagnostics
        );
    }
}

#[test]
fn a_minus_before_an_octal_goes_into_the_error_as_tsc_writes_it() {
    // TypeScript 6.0.3's `transpileModule`: the error starts a byte before the number.
    for (source, message, start, end) in [
        (
            "let a = -010;",
            "Octal literals are not allowed. Use the syntax '-0o10'.",
            8,
            12,
        ),
        (
            "type T = -010;",
            "Octal literals are not allowed. Use the syntax '-0o10'.",
            9,
            13,
        ),
        (
            "let a = - 010;",
            "Octal literals are not allowed. Use the syntax '-0o10'.",
            9,
            13,
        ),
        (
            "let a = -(010);",
            "Octal literals are not allowed. Use the syntax '0o10'.",
            10,
            13,
        ),
        (
            "let a = -08;",
            "Decimals with leading zeros are not allowed.",
            9,
            11,
        ),
    ] {
        assert_stops(source, message, (start, end));
    }
}

/// ts.compile stops at `source` with tsc's `message`, from `start` to `end`.
fn assert_stops(source: &str, message: &str, (start, end): (u32, u32)) {
    let output = task(source, "ts.compile/default");
    assert!(output.files.is_empty(), "{source}");
    let error = &output.diagnostics[0];
    assert_eq!(error.code, "parse_error", "{source}");
    assert_eq!(error.message, message, "{source}");
    assert_eq!(
        (error.span.start_offset, error.span.end_offset),
        (start, end),
        "{source}"
    );
}
