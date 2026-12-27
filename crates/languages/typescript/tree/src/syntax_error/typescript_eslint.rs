//! What typescript-eslint throws for a syntax error: tsc's message for most codes, its own for
//! the checks it makes itself. The codes it lets through, such as a duplicate declaration, are
//! not here.

use std::borrow::Cow;

use oxc_diagnostics::OxcDiagnostic;

use super::{Find, Locator, SyntaxError, TypescriptEslintAt, locate, typescript_code};

/// The message of a code, where `{0}` stands for the name or token oxc's message quotes. Those of
/// 1070, 1071, 1090, 1267, 1450, 2404, 2483 and 2499 are typescript-eslint's words, the others
/// tsc's.
const MESSAGES: [(u32, &str); 38] = [
    (1005, "'{0}' expected."),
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
    (1127, "Invalid character."),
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
    "1015", "1016", "1021", "1029", "1038", "1039", "1047", "1049", "1051", "1093", "1094", "1095",
    "1096", "1108", "1147", "1194", "1232", "1233", "1243", "1257", "1267", "1276", "1308", "2304",
    "2368", "2371", "2390", "2391", "2681", "5085", "18010",
];

/// The codes of TypeScript 6.0.3's parser and scanner, whose first error typescript-eslint throws
/// before it checks anything itself.
const PARSER_CODES: [u32; 141] = [
    1002, 1003, 1005, 1007, 1010, 1011, 1012, 1034, 1068, 1069, 1109, 1110, 1121, 1124, 1125, 1126,
    1127, 1128, 1129, 1130, 1131, 1132, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1142, 1144, 1145,
    1146, 1160, 1161, 1177, 1178, 1179, 1180, 1181, 1198, 1199, 1209, 1223, 1228, 1260, 1351, 1352,
    1353, 1357, 1359, 1369, 1381, 1382, 1385, 1386, 1387, 1388, 1389, 1390, 1433, 1434, 1435, 1436,
    1437, 1438, 1439, 1440, 1441, 1442, 1443, 1472, 1477, 1478, 1487, 1488, 1489, 1490, 1499, 1500,
    1501, 1502, 1503, 1504, 1505, 1506, 1507, 1508, 1509, 1510, 1511, 1512, 1513, 1514, 1515, 1516,
    1517, 1518, 1519, 1520, 1521, 1522, 1523, 1524, 1525, 1526, 1527, 1528, 1529, 1530, 1531, 1532,
    1533, 1534, 1535, 1536, 1537, 1538, 2427, 2457, 2657, 2754, 2809, 2819, 6188, 6189, 8033, 8034,
    8039, 17002, 17006, 17007, 17008, 17014, 17015, 17021, 18009, 18016, 18026, 18029, 18030,
];

/// oxc's message for a missing semicolon, the one 1005 that quotes no token.
const MISSING_SEMICOLON: &str =
    "Expected a semicolon or an implicit semicolon after a statement, but found none";

impl SyntaxError {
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
        let argument = if code == 1005 && message == MISSING_SEMICOLON {
            ";"
        } else {
            first_quoted(message)?
        };
        Some(Cow::Owned(template.replace("{0}", argument)))
    }
}

/// Where typescript-eslint throws `error`, in the tree `visit` walks, which labels sit `shift`
/// bytes before the document's: it reports an abstract field's initializer, and an optional
/// chain's tagged template as a whole.
pub(crate) fn typescript_eslint_at(
    error: &OxcDiagnostic,
    visit: impl FnOnce(&mut Locator),
    shift: u32,
) -> TypescriptEslintAt {
    let find = match typescript_code(error) {
        Some(1267) => Find::Initializer,
        Some(1358) => Find::OptionalTag,
        _ => return TypescriptEslintAt::Label,
    };
    let Some(label) = error.labels.first() else {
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

/// The error of `errors`, oxc's in its order, that typescript-eslint throws.
///
/// It is the first of tsc's parser's errors, or else the first of the checks typescript-eslint
/// makes, unless an error whose code is unknown comes before it; `None` for no errors.
#[must_use]
pub fn typescript_eslint_error(errors: &[SyntaxError]) -> Option<&SyntaxError> {
    let at = |error: &&SyntaxError| error.diagnostic.span.start_offset;
    let first = |keep: &dyn Fn(u32) -> bool| {
        errors
            .iter()
            .filter(|error| error.typescript_code.is_some_and(keep))
            .min_by_key(at)
    };
    let thrown = first(&|code| PARSER_CODES.contains(&code)).or_else(|| first(&has_message));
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
    PARSER_CODES.contains(&code) || has_message(code)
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
