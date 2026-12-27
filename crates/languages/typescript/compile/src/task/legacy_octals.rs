//! The legacy octal numbers and escapes that TypeScript's scanner refuses in any mode, which oxc
//! refuses only in strict code, and only in its checker.

use oxc_ast::ast::{JSXAttributeValue, NumericLiteral, Program, StringLiteral};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;

/// The first legacy octal in `program`, with tsc's message for it.
pub(super) fn first_legacy_octal(program: &Program<'_>) -> Option<(String, Span)> {
    if !may_hold_one(program.source_text.as_bytes()) {
        return None;
    }
    let mut find = Find(None);
    find.visit_program(program);
    find.0
}

/// Whether `text` has a digit after a backslash or after a zero that may open a number, as every
/// legacy octal does: most files have neither, and the scan costs far less than the walk.
fn may_hold_one(text: &[u8]) -> bool {
    let digit_after = |index: usize| text.get(index + 1).is_some_and(u8::is_ascii_digit);
    // A zero after a letter, a digit, `_` or `$` is inside a word or a number.
    let opens = |index: usize| {
        index == 0
            || !matches!(text[index - 1], b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$')
    };
    memchr::memchr_iter(b'\\', text).any(digit_after)
        || memchr::memchr_iter(b'0', text).any(|index| digit_after(index) && opens(index))
}

struct Find(Option<(String, Span)>);

impl Find {
    fn found(&mut self, message: String, span: Span) {
        if self
            .0
            .as_ref()
            .is_none_or(|(_, first)| span.start < first.start)
        {
            self.0 = Some((message, span));
        }
    }
}

impl<'a> Visit<'a> for Find {
    fn visit_numeric_literal(&mut self, it: &NumericLiteral<'a>) {
        let Some(raw) = it.raw else { return };
        let [b'0', digits @ ..] = raw.as_bytes() else {
            return;
        };
        if !digits.first().is_some_and(u8::is_ascii_digit) {
            return;
        }
        let message = if digits.iter().all(|b| matches!(b, b'0'..=b'7')) {
            // tsc writes the digits again without the leading zeros, as `0o10` for `010`.
            let octal = raw.trim_start_matches('0');
            let octal = if octal.is_empty() { "0" } else { octal };
            format!("Octal literals are not allowed. Use the syntax '0o{octal}'.")
        } else {
            "Decimals with leading zeros are not allowed.".to_owned()
        };
        self.found(message, it.span);
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        let Some(raw) = it.raw else { return };
        if let Some((message, start, len)) = first_escape(raw.as_bytes()) {
            let start = it.span.start + start;
            self.found(message, Span::new(start, start + len));
        }
    }

    // A JSX attribute's string holds no escapes.
    fn visit_jsx_attribute_value(&mut self, it: &JSXAttributeValue<'a>) {
        if !matches!(it, JSXAttributeValue::StringLiteral(_)) {
            walk::walk_jsx_attribute_value(self, it);
        }
    }
}

/// tsc's `scanEscapeSequence` for the first legacy escape in the string `raw`: its message, and
/// where it starts in `raw` and how long it is.
fn first_escape(raw: &[u8]) -> Option<(String, u32, u32)> {
    let mut index = 0;
    while index + 1 < raw.len() {
        if raw[index] != b'\\' {
            index += 1;
            continue;
        }
        let first = raw[index + 1];
        let next = raw.get(index + 2).copied();
        match first {
            b'0' if !next.is_some_and(|b| b.is_ascii_digit()) => {}
            b'0'..=b'7' => {
                // Up to three octal digits, the third only after a first of `0` to `3`.
                let mut value = u32::from(first - b'0');
                let mut len = 2;
                if let Some(second @ b'0'..=b'7') = next {
                    value = value * 8 + u32::from(second - b'0');
                    len = 3;
                    if first <= b'3'
                        && let Some(third @ b'0'..=b'7') = raw.get(index + 3).copied()
                    {
                        value = value * 8 + u32::from(third - b'0');
                        len = 4;
                    }
                }
                let message = format!(
                    "Octal escape sequences are not allowed. Use the syntax '\\x{value:02x}'."
                );
                return Some((message, index as u32, len));
            }
            b'8' | b'9' => {
                let message = format!("Escape sequence '\\{}' is not allowed.", char::from(first));
                return Some((message, index as u32, 2));
            }
            _ => {}
        }
        index += 2;
    }
    None
}

#[cfg(test)]
mod tests;
