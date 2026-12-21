//! The text TypeScript's emit prints a literal with, which is not always its source text.

use std::borrow::Cow;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BigIntLiteral, Expression, NumericLiteral, PrivateFieldExpression, Program,
    StaticMemberExpression, TSInterfaceDeclaration, TSType,
};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::GetSpan;
use oxc_syntax::line_terminator::is_line_terminator;

/// TypeScript's `canUseOriginalText` (6.0.3 at 050880ce59, `src/compiler/utilities.ts:2036`).
///
/// Where it does not allow a literal's source text, the emit prints the text the scanner keeps.
/// A bigint never keeps its text; a number keeps it unless `TokenFlags.IsInvalid` holds. The
/// separators an ES2021 target allows stay. A number a property access follows gets the dot the
/// emit writes after it, as `with_dot` says. It runs before the types go, as it reads them.
pub struct OriginalText<'o> {
    allocator: &'o Allocator,
    source_text: &'o str,
}

impl std::fmt::Debug for OriginalText<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalText").finish_non_exhaustive()
    }
}

impl<'o> OriginalText<'o> {
    #[must_use]
    pub const fn new(allocator: &'o Allocator) -> Self {
        Self {
            allocator,
            source_text: "",
        }
    }

    fn numeric_member(&self, object: &mut Expression<'o>, property: u32, optional: bool) {
        if !optional
            && self.dot_follows(object, property)
            && let Some(number) = number_in(object)
            && let Some(text) = with_dot(number)
        {
            number.raw = Some(self.allocator.alloc_str(&text).into());
        }
    }
}

impl<'o> VisitMut<'o> for OriginalText<'o> {
    fn visit_program(&mut self, it: &mut Program<'o>) {
        self.source_text = it.source_text;
        walk_mut::walk_program(self, it);
    }

    fn visit_numeric_literal(&mut self, it: &mut NumericLiteral<'o>) {
        // The scanner's text for an invalid number is `"" + value`, which the printer gives one
        // without a raw.
        if it.raw.is_some_and(|raw| is_invalid(&raw)) {
            it.raw = None;
        }
    }

    fn visit_static_member_expression(&mut self, it: &mut StaticMemberExpression<'o>) {
        walk_mut::walk_static_member_expression(self, it);
        self.numeric_member(&mut it.object, it.property.span.start, it.optional);
    }

    fn visit_private_field_expression(&mut self, it: &mut PrivateFieldExpression<'o>) {
        walk_mut::walk_private_field_expression(self, it);
        self.numeric_member(&mut it.object, it.field.span.start, it.optional);
    }

    // The types go, so their literals are not emitted.
    fn visit_ts_type(&mut self, _: &mut TSType<'o>) {}

    fn visit_ts_interface_declaration(&mut self, _: &mut TSInterfaceDeclaration<'o>) {}

    fn visit_big_int_literal(&mut self, it: &mut BigIntLiteral<'o>) {
        it.raw = it.raw.and_then(|raw| match scanned_hexadecimal(&raw)? {
            Cow::Borrowed(_) => Some(raw),
            Cow::Owned(text) => Some(self.allocator.alloc_str(&text).into()),
        });
    }
}

/// `TokenFlags.IsInvalid` of a number the parser accepts: `Octal` (`010`) and
/// `ContainsLeadingZero` (`08`, `09.5`), both a `0` followed by a digit (`scanner.ts:1236`).
/// `ContainsInvalidSeparator` and `ContainsInvalidEscape` are parse errors here.
const fn is_invalid(raw: &str) -> bool {
    matches!(raw.as_bytes(), [b'0', b'0'..=b'9', ..])
}

/// The scanner's text for a hexadecimal bigint: its digits lowercased, without separators
/// (`scanner.ts:1378`). Any other bigint's is its decimal value plus `n` (`scanner.ts:1869`),
/// which the printer gives one without a raw.
fn scanned_hexadecimal(raw: &str) -> Option<Cow<'_, str>> {
    let digits = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))?;
    if raw.starts_with("0x") && !digits.bytes().any(|b| b == b'_' || b.is_ascii_uppercase()) {
        return Some(Cow::Borrowed(raw));
    }
    let mut text = String::with_capacity(raw.len());
    text.push_str("0x");
    text.extend(
        digits
            .chars()
            .filter(|c| *c != '_')
            .map(|c| c.to_ascii_lowercase()),
    );
    Some(Cow::Owned(text))
}

impl OriginalText<'_> {
    /// The rest of TypeScript's `shouldEmitDotDot` (6.0.3 at 050880ce59,
    /// `src/compiler/emitter.ts:2647`), read from the source between the number in `object` and
    /// the property at `property`: the emit writes no second dot after a number in parentheses it
    /// keeps, which `mayNeedDotDotForPropertyAccess` does not see as a number, nor after a comment
    /// or a line break it writes before the dot (`hasTrailingComment`, `hasTrailingWhitespace`).
    /// The tree keeps none of the three.
    fn dot_follows(&self, object: &Expression<'_>, property: u32) -> bool {
        self.end_of_number(object, property).is_some_and(|end| {
            // A range outside the source is a node a transform built, which no line break precedes.
            (self.source_text.get(end as usize..property as usize)).is_none_or(|between| {
                let before_dot = between.split_once('.').map_or(between, |(dot, _)| dot);
                before_dot.chars().all(is_white_space_single_line)
            })
        })
    }

    /// Where `expression` ends, with the parentheses the emit drops around it, which all end by
    /// `limit`; `None` unless it is a number and only assertions around it, with no parentheses
    /// the emit keeps and no comment it writes after any of them.
    fn end_of_number(&self, expression: &Expression<'_>, limit: u32) -> Option<u32> {
        let span = expression.span();
        let assertion = match expression {
            Expression::NumericLiteral(_) => false,
            Expression::TSNonNullExpression(e) => {
                self.end_of_number(&e.expression, span.end)?;
                false
            }
            Expression::TSAsExpression(e) => {
                self.end_of_number(&e.expression, span.end)?;
                true
            }
            Expression::TSSatisfiesExpression(e) => {
                self.end_of_number(&e.expression, span.end)?;
                true
            }
            Expression::TSTypeAssertion(e) => {
                self.end_of_number(&e.expression, span.end)?;
                true
            }
            _ => return None,
        };
        let mut end = span.end;
        loop {
            let Some(rest) = self.source_text.get(end as usize..limit as usize) else {
                return Some(end);
            };
            let next =
                rest.trim_start_matches(|c| is_white_space_single_line(c) || is_line_terminator(c));
            if next.starts_with('/') {
                return None;
            }
            let Some(after) = next.strip_prefix(')') else {
                return Some(end);
            };
            if !assertion {
                return None;
            }
            end = limit - u32::try_from(after.len()).ok()?;
        }
    }
}

/// The number the assertions of `expression` are around.
fn number_in<'e, 'a>(expression: &'e mut Expression<'a>) -> Option<&'e mut NumericLiteral<'a>> {
    match expression {
        Expression::NumericLiteral(number) => Some(number),
        Expression::TSNonNullExpression(e) => number_in(&mut e.expression),
        Expression::TSAsExpression(e) => number_in(&mut e.expression),
        Expression::TSSatisfiesExpression(e) => number_in(&mut e.expression),
        Expression::TSTypeAssertion(e) => number_in(&mut e.expression),
        _ => None,
    }
}

/// TypeScript's `isWhiteSpaceSingleLine` (6.0.3 at 050880ce59, `src/compiler/scanner.ts:557-572`),
/// which, unlike JavaScript's white space, includes U+0085 and U+200B.
const fn is_white_space_single_line(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\u{b}' | '\u{c}' | '\u{a0}' | '\u{85}' | '\u{1680}' | '\u{2000}'
            ..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// TypeScript's `mayNeedDotDotForPropertyAccess` (6.0.3 at 050880ce59,
/// `src/compiler/emitter.ts:2668`): the text of `number`, which a property access follows, with a
/// dot after it, where the text has no radix prefix, no dot and no exponent. The text is the raw,
/// or for a number without one `"" + value`, which has a dot or an exponent unless it is an
/// integer below 1e21.
fn with_dot(number: &NumericLiteral<'_>) -> Option<String> {
    let Some(raw) = number.raw else {
        let integer = number.value.fract() == 0.0 && number.value.abs() < 1e21;
        return integer.then(|| format!("{}.", number.value));
    };
    let prefixed = matches!(
        raw.as_bytes(),
        [b'0', b'x' | b'X' | b'b' | b'B' | b'o' | b'O', ..]
    );
    let dotted = raw.bytes().any(|b| matches!(b, b'.' | b'e' | b'E'));
    (!prefixed && !dotted).then(|| format!("{raw}."))
}
