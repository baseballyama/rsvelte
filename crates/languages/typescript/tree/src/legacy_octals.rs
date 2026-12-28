//! The legacy octal numbers and escapes that TypeScript's scanner refuses in any mode, which oxc
//! refuses only in strict code, and only in its checker.

use oxc_ast::ast::{Expression, NumericLiteral, Program, StringLiteral, UnaryExpression};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;
use oxc_syntax::operator::UnaryOperator;

/// The first legacy octal in `program`, with tsc's message for it and where tsc reports it.
#[must_use]
pub fn first_legacy_octal(program: &Program<'_>) -> Option<(String, Span)> {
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
        let Some(legacy) = it.raw.as_ref().and_then(|raw| Legacy::of(raw.as_str())) else {
            return;
        };
        let message = match legacy {
            Legacy::Octal(digits) => octal_message("", digits),
            Legacy::LeadingZero => "Decimals with leading zeros are not allowed.".to_owned(),
        };
        self.found(message, it.span);
    }

    // tsc writes a `-` right before an octal into its message, and starts the error one byte
    // before the number, whatever stands between them. A number in parentheses, which the tree
    // drops, ends before the expression does.
    fn visit_unary_expression(&mut self, it: &UnaryExpression<'a>) {
        if it.operator == UnaryOperator::UnaryNegation
            && let Expression::NumericLiteral(number) = &it.argument
            && number.span.end == it.span.end
            && let Some(Legacy::Octal(digits)) =
                number.raw.as_ref().and_then(|raw| Legacy::of(raw.as_str()))
        {
            let span = Span::new(number.span.start - 1, number.span.end);
            return self.found(octal_message("-", digits), span);
        }
        walk::walk_unary_expression(self, it);
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        let Some(raw) = it.raw else { return };
        if let Some((message, start, len)) = first_escape(raw.as_bytes()) {
            let start = it.span.start + start;
            self.found(message, Span::new(start, start + len));
        }
    }
}

/// A number tsc's scanner refuses, as its source text reads.
enum Legacy<'a> {
    /// Only octal digits after the `0`, which this holds without their leading zeros.
    Octal(&'a str),
    /// A `8` or a `9` among the digits after the `0`.
    LeadingZero,
}

impl<'a> Legacy<'a> {
    fn of(raw: &'a str) -> Option<Self> {
        let digits = raw.strip_prefix('0')?;
        if !digits.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        if !digits.bytes().all(|b| matches!(b, b'0'..=b'7')) {
            return Some(Self::LeadingZero);
        }
        let octal = digits.trim_start_matches('0');
        Some(Self::Octal(if octal.is_empty() { "0" } else { octal }))
    }
}

/// tsc's message for an octal of `digits`, as `0o10` for `010`, after `sign`.
fn octal_message(sign: &str, digits: &str) -> String {
    format!("Octal literals are not allowed. Use the syntax '{sign}0o{digits}'.")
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
