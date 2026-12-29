//! What typescript-eslint throws for a syntax error: tsc's message for most codes, its own for
//! the checks it makes itself. The codes it lets through, such as a duplicate declaration, are
//! not here.

use std::borrow::Cow;

use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{Kind, Token};

use super::{
    Find, Locator, SyntaxError, TYPESCRIPT_PARSER_CODES, TypescriptEslintAt, locate,
    typescript_code,
};

/// The message of a code, where `{0}` stands for the name or token oxc's message quotes. Those of
/// 1070, 1071, 1090, 1267, 1450, 2404, 2483 and 2499 are typescript-eslint's words, the others
/// tsc's.
const MESSAGES: [(u32, &str); 44] = [
    (1002, "Unterminated string literal."),
    (1005, "'{0}' expected."),
    (1010, "'*/' expected."),
    (
        1024,
        "'readonly' modifier can only appear on a property declaration or index signature.",
    ),
    (1028, "Accessibility modifier already seen."),
    (
        1031,
        "'{0}' modifier cannot appear on class elements of this kind.",
    ),
    (1042, "'{0}' modifier cannot be used here."),
    (
        1044,
        "'{0}' modifier cannot appear on a module or namespace element.",
    ),
    (1070, "'{0}' modifier cannot appear on a type member"),
    (1071, "'{0}' modifier cannot appear on an index signature"),
    (
        1090,
        "A parameter property is only allowed in a constructor implementation.",
    ),
    (1097, "'{0}' list cannot be empty."),
    (1098, "Type parameter list cannot be empty."),
    (1099, "Type argument list cannot be empty."),
    (1109, "Expression expected."),
    (1110, "Type expected."),
    (1125, "Hexadecimal digit expected."),
    (1127, "Invalid character."),
    (1160, "Unterminated template literal."),
    (1161, "Unterminated regular expression literal."),
    (1172, "'extends' clause already seen."),
    (1173, "'extends' clause must precede 'implements' clause."),
    (1174, "Classes can only extend a single class."),
    (
        1176,
        "Interface declaration cannot have 'implements' clause.",
    ),
    (1206, "Decorators are not valid here."),
    (
        1209,
        "Invalid optional chain from new expression. Did you mean to call '{0}()'?",
    ),
    (
        1242,
        "'abstract' modifier can only appear on a class, method, or property declaration.",
    ),
    (
        1245,
        "Method '{0}' cannot have an implementation because it is marked abstract.",
    ),
    (
        1275,
        "'accessor' modifier can only appear on a property declaration.",
    ),
    (
        1358,
        "Tagged template expressions are not permitted in an optional chain.",
    ),
    (1434, "Unexpected keyword or identifier."),
    (1267, "Abstract property cannot have an initializer."),
    (1435, "Unknown keyword or identifier. Did you mean '{0}'?"),
    (
        1450,
        "Dynamic import requires exactly one or two arguments.",
    ),
    (
        1477,
        "An instantiation expression cannot be followed by a property access.",
    ),
    (1489, "Decimals with leading zeros are not allowed."),
    (
        2369,
        "A parameter property is only allowed in a constructor implementation.",
    ),
    (
        2404,
        "The variable declaration of a 'for...in' statement cannot have a type annotation.",
    ),
    (2452, "An enum member cannot have a numeric name."),
    (
        2483,
        "The variable declaration of a 'for...of' statement cannot have a type annotation.",
    ),
    (
        2499,
        "Interface declaration can only extend an identifier/qualified name with optional type \
         arguments.",
    ),
    (17008, "JSX element '{0}' has no corresponding closing tag."),
    (17014, "JSX fragment has no corresponding closing tag."),
    (18006, "Classes may not have a field named 'constructor'."),
];

/// The codes of errors oxc reports that typescript-eslint does not throw from the parse.
///
/// tsc's checker reports them, and typescript-eslint lets most through; it throws 1039 and 1267
/// from its own check of the tree, which a host that reads a program as typescript-eslint makes
/// itself. Such a host leaves them unchecked.
pub const TYPESCRIPT_ESLINT_UNCHECKED: &[&str] = &[
    "1013", "1015", "1016", "1021", "1029", "1038", "1039", "1047", "1049", "1051", "1093", "1094",
    "1095", "1096", "1108", "1147", "1194", "1232", "1233", "1243", "1257", "1267", "1276", "1308",
    "2304", "2368", "2371", "2390", "2391", "2414", "2427", "2431", "2457", "2681", "5085",
    "18010",
];

/// oxc's message for a missing semicolon, the one 1005 that quotes no token.
const MISSING_SEMICOLON: &str =
    "Expected a semicolon or an implicit semicolon after a statement, but found none";

impl SyntaxError {
    /// Whether typescript-eslint throws this error from its check of the parsed tree, which any
    /// error tsc reports as it parses comes before.
    #[must_use]
    pub fn is_typescript_eslint_check(&self) -> bool {
        self.typescript_code
            .is_some_and(|code| !TYPESCRIPT_PARSER_CODES.contains(&code))
    }

    /// typescript-eslint's message for this error, which it reports where oxc labels it; `None`
    /// for an error it does not throw on, or whose message this does not know.
    #[must_use]
    pub fn typescript_eslint_message(&self) -> Option<Cow<'static, str>> {
        if self.typescript_eslint_at == TypescriptEslintAt::Through {
            return None;
        }
        let code = self.typescript_code?;
        let (_, template) = MESSAGES.iter().find(|(number, _)| *number == code)?;
        if !template.contains("{0}") {
            return Some(Cow::Borrowed(template));
        }
        let message = self.diagnostic.message.as_str();
        // oxc gives some of tsc's messages whole, whose quoted text may hold a quote itself.
        if let Some((prefix, suffix)) = template.split_once("{0}")
            && message.len() >= prefix.len() + suffix.len()
            && message.starts_with(prefix)
            && message.ends_with(suffix)
        {
            return Some(Cow::Owned(message.to_owned()));
        }
        let argument = if code == 1005 && message == MISSING_SEMICOLON {
            ";"
        } else {
            first_quoted(message)?
        };
        Some(Cow::Owned(template.replace("{0}", argument)))
    }
}

/// Where typescript-eslint throws `error`, of `text`, which oxc read as `tokens`, in the tree
/// `visit` walks if oxc recovered one, which labels sit `shift` bytes before the document's: it
/// reports an abstract field's initializer, an optional chain's tagged template as a whole, an
/// instantiation expression before a property access at its type arguments, and a string, a
/// template or a comment left open where it stops, before the line break that ends a string.
pub(crate) fn typescript_eslint_at(
    error: &OxcDiagnostic,
    (text, tokens): (&str, &[Token]),
    visit: Option<impl FnOnce(&mut Locator)>,
    shift: u32,
) -> TypescriptEslintAt {
    if let Some(at) = hex_escape_at(error, text) {
        return TypescriptEslintAt::Offset(at + shift);
    }
    let find = match typescript_code(error) {
        Some(code @ (1002 | 1010 | 1160)) => {
            let Some(label) = error.labels.first() else {
                return TypescriptEslintAt::Label;
            };
            let end = label.offset() + label.len();
            let line_break = match text.get(..end as usize) {
                Some(read) if code == 1002 => ending_line_break(read),
                _ => 0,
            };
            return TypescriptEslintAt::Offset(end - line_break + shift);
        }
        // oxc's label ends at the `>` that closes the type arguments, or at the `.` after it.
        Some(1477) => {
            let opening = (error.labels.first())
                .and_then(|label| opening_angle(tokens, label.offset() + label.len()));
            return opening.map_or(TypescriptEslintAt::Label, |at| {
                TypescriptEslintAt::Offset(at + shift)
            });
        }
        Some(1267) => Find::Initializer,
        Some(1358) => Find::OptionalTag,
        _ => return TypescriptEslintAt::Label,
    };
    let (Some(label), Some(visit)) = (error.labels.first(), visit) else {
        return TypescriptEslintAt::Label;
    };
    let end = label.offset() + label.len();
    match locate(label.offset(), end, find, visit) {
        Some((at, _)) => TypescriptEslintAt::Offset(at + shift),
        // It checks a tag in an optional chain, not a template right after `?.`.
        None if matches!(find, Find::OptionalTag) => TypescriptEslintAt::Through,
        None => TypescriptEslintAt::Label,
    }
}

/// The start of the `<` that the last `>` of `tokens` before `end`, or before a `.` there,
/// closes, counting the angle brackets between them.
fn opening_angle(tokens: &[Token], end: u32) -> Option<u32> {
    let mut read = &tokens[..tokens.partition_point(|token| token.end() <= end)];
    if let [rest @ .., last] = read
        && matches!(last.kind(), Kind::Dot | Kind::QuestionDot)
    {
        read = rest;
    }
    let (closing, before) = read.split_last()?;
    if closing.kind() != Kind::RAngle {
        return None;
    }
    let mut depth = 1u32;
    for token in before.iter().rev() {
        let (opens, closes) = match token.kind() {
            Kind::LAngle | Kind::LtEq => (1, 0),
            Kind::ShiftLeft | Kind::ShiftLeftEq => (2, 0),
            Kind::RAngle | Kind::GtEq => (0, 1),
            Kind::ShiftRight | Kind::ShiftRightEq => (0, 2),
            Kind::ShiftRight3 => (0, 3),
            _ => (0, 0),
        };
        depth += closes;
        if opens >= depth {
            return Some(token.start() + opens - depth);
        }
        depth -= opens;
    }
    None
}

/// The length of the line break that ends the string oxc read as `read`, which its label holds;
/// none where a `\` escapes it and the string goes on. tsc's scanner ends a string only at a
/// `\n` or a `\r`, not at U+2028 or U+2029.
fn ending_line_break(read: &str) -> u32 {
    let Some(last) = read
        .chars()
        .next_back()
        .filter(|&c| matches!(c, '\n' | '\r'))
    else {
        return 0;
    };
    let before = &read[..read.len() - last.len_utf8()];
    let before = match last {
        '\n' => before.strip_suffix('\r').unwrap_or(before),
        _ => before,
    };
    let escapes = before.bytes().rev().take_while(|&b| b == b'\\').count();
    if escapes % 2 == 1 {
        0
    } else {
        last.len_utf8() as u32
    }
}

/// Where tsc expects the hexadecimal digit that `error`, oxc's escape left short in a string of
/// `text` such as `"\x`, lacks: after the digits there are. tsc reports it as 1125.
pub(crate) fn hex_escape_at(error: &OxcDiagnostic, text: &str) -> Option<u32> {
    if error.code.number.is_some() || error.message != "Invalid escape sequence" {
        return None;
    }
    let start = error.labels.first()?.offset();
    let escape = text.get(start as usize..)?;
    let digits: u8 = match escape.as_bytes() {
        [b'\\', b'x', ..] => 2,
        [b'\\', b'u', b'{', ..] => return None,
        [b'\\', b'u', ..] => 4,
        _ => return None,
    };
    let hex = |b: &&u8| b.is_ascii_hexdigit();
    let found = (escape.as_bytes()[2..]
        .iter()
        .take(digits.into())
        .take_while(hex))
    .fold(0_u8, |count, _| count + 1);
    (found < digits).then_some(start + 2 + u32::from(found))
}

/// The error of `errors`, oxc's in its order, that typescript-eslint throws.
///
/// It is the first of tsc's parser's errors, or else the first of the checks typescript-eslint
/// makes, unless an error whose code is unknown comes before it; `None` for no errors.
#[must_use]
pub fn typescript_eslint_error(errors: &[SyntaxError]) -> Option<&SyntaxError> {
    // tsc reports its errors as it reads, so in the order of where it reports them, and a token
    // left open once it has read to where it stops.
    let at = |error: &&SyntaxError| {
        let left_open = matches!(error.typescript_code, Some(1002 | 1010 | 1160));
        (error.typescript_eslint_offset(), left_open)
    };
    let first = |keep: &dyn Fn(u32) -> bool| {
        errors
            .iter()
            .filter(|error| error.typescript_code.is_some_and(keep))
            .min_by_key(at)
    };
    let thrown =
        first(&|code| TYPESCRIPT_PARSER_CODES.contains(&code)).or_else(|| first(&has_message));
    let unknown = errors
        .iter()
        .filter(|error| error.typescript_code.is_none())
        .min_by_key(at);
    match (thrown, unknown) {
        (Some(thrown), Some(unknown)) if at(&unknown) < at(&thrown) => Some(unknown),
        (Some(thrown), _) => Some(thrown),
        (None, unknown) => unknown.or_else(|| errors.first()),
    }
}

/// Whether typescript-eslint throws an error of `code`: tsc's parser reports it, or
/// typescript-eslint checks it with these words.
pub(crate) fn thrown(code: u32) -> bool {
    TYPESCRIPT_PARSER_CODES.contains(&code) || has_message(code)
}

fn has_message(code: u32) -> bool {
    MESSAGES.iter().any(|(number, _)| *number == code)
}

/// The first part of `message` between a pair of `'` or of `` ` ``.
fn first_quoted(message: &str) -> Option<&str> {
    let (open, rest) = message
        .char_indices()
        .find(|&(_, c)| c == '\'' || c == '`')
        .map(|(at, c)| (c, &message[at + 1..]))?;
    rest.split_once(open).map(|(quoted, _)| quoted)
}

mod checks;
pub(crate) use checks::checks;
pub use checks::typescript_eslint_check;

#[cfg(test)]
mod tests;
