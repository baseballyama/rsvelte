//! oxc's syntax errors as the document's diagnostics, with where acorn's expression ends for a
//! host whose parser is acorn.

pub use locator::Locator;
use locator::{Find, locate};
use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::Token;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;

/// A syntax error, in oxc's words.
#[derive(Clone, Debug)]
pub struct SyntaxError {
    pub diagnostic: Diagnostic,
    /// Where acorn, which reads no TypeScript, ends the expression before the text oxc rejected:
    /// at a type assertion's keyword, or inside a number it reads shorter. A template goes on
    /// from there, and a program fails there with "Unexpected token".
    pub acorn_stops_at: Option<u32>,
    /// How acorn reads the head of an arrow it does not take, before its stop, where oxc may not,
    /// such as `(a: T)` before an arrow after a line break.
    pub acorn_head: Option<Box<ReadHead>>,
    /// The number of tsc's diagnostic for it, when oxc gives one.
    pub typescript_code: Option<u32>,
    /// For a name declared twice, where the second declaration is, which oxc labels second.
    pub redeclared_at: Option<u32>,
    /// Where typescript-eslint throws it.
    pub typescript_eslint_at: TypescriptEslintAt,
}

/// Where typescript-eslint throws a syntax error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TypescriptEslintAt {
    /// Where oxc labels it, if typescript-eslint throws its code.
    #[default]
    Label,
    /// At this offset of the document.
    Offset(u32),
    /// Nowhere: it lets this one through, though it throws others of its code.
    Through,
}

impl From<SyntaxError> for Diagnostic {
    fn from(error: SyntaxError) -> Self {
        error.diagnostic
    }
}

/// The first error, at the place oxc labels `shift` bytes later, or at `fallback` when it labels
/// none. `text` is what oxc read, which the labels index, and `tokens` what it read of it.
pub fn syntax_error(
    errors: impl IntoIterator<Item = OxcDiagnostic>,
    text: &str,
    tokens: &[Token],
    fallback: u32,
    shift: u32,
) -> SyntaxError {
    let fallback = fallback + shift;
    let Some(error) = errors.into_iter().next() else {
        return SyntaxError {
            diagnostic: Diagnostic::error(
                "parse_error",
                "invalid syntax",
                Span::new(fallback, fallback),
            ),
            acorn_stops_at: None,
            acorn_head: None,
            typescript_code: None,
            redeclared_at: None,
            typescript_eslint_at: TypescriptEslintAt::Label,
        };
    };
    // acorn raises an unterminated template at the part's first character, after its `` ` `` or
    // `}`.
    let opener = u32::from(typescript_code(&error) == Some(1160));
    let span = error.labels.first().map_or_else(
        || Span::new(fallback, fallback),
        |label| {
            let start = label.offset() + shift;
            Span::new(start + opener, (start + label.len()).max(start + opener))
        },
    );
    SyntaxError {
        diagnostic: Diagnostic::error("parse_error", error.message.to_string(), span),
        acorn_stops_at: acorn_stop(&error, text, (tokens, None), None::<fn(&mut Locator)>)
            .map(|stop| stop.at + shift),
        acorn_head: None,
        typescript_code: typescript_code(&error)
            .or_else(|| typescript_eslint::hex_escape_at(&error, text).map(|_| 1125)),
        redeclared_at: (typescript_code(&error) == Some(2300))
            .then(|| error.labels.get(1).map(|label| label.offset() + shift))
            .flatten(),
        // Where it stands without the tree; a caller with the tree places it again.
        typescript_eslint_at: typescript_eslint_at(
            &error,
            (text, tokens),
            None::<fn(&mut Locator)>,
            shift,
        ),
    }
}

/// The number of `error`'s tsc diagnostic.
pub(crate) fn typescript_code(error: &OxcDiagnostic) -> Option<u32> {
    if error.code.scope.as_deref() != Some("TS") {
        return None;
    }
    error.code.number.as_deref()?.parse().ok()
}

impl SyntaxError {
    /// Where typescript-eslint throws it, if it throws it.
    #[must_use]
    pub const fn typescript_eslint_offset(&self) -> u32 {
        match self.typescript_eslint_at {
            TypescriptEslintAt::Offset(at) => at,
            TypescriptEslintAt::Label | TypescriptEslintAt::Through => {
                self.diagnostic.span.start_offset
            }
        }
    }

    /// Where the error is reported: where acorn stops, or where oxc labels it.
    #[must_use]
    pub const fn reported_at(&self) -> u32 {
        match self.acorn_stops_at {
            Some(at) => at,
            None => self.diagnostic.span.start_offset,
        }
    }
}

/// The grammar rules a host's parser does not check, whose errors the trees let pass.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Unchecked {
    /// The rules with these codes.
    Rules(&'static &'static [&'static str]),
    /// Every rule TypeScript's parser does not check, which only its checker reports.
    Checker,
}

impl Unchecked {
    pub(crate) fn contains(self, number: &str) -> bool {
        match self {
            Self::Rules(codes) => codes.contains(&number),
            Self::Checker => number.parse().is_ok_and(|code| {
                !TYPESCRIPT_PARSER_CODES.contains(&code) && !TREE_DROPS_OR_MOVES.contains(&code)
            }),
        }
    }
}

/// Checker errors whose recovered tree drops or moves what tsc prints, so no emit can match tsc's:
/// a misplaced `static` or `async` it keeps, and a decorator it prints as written where
/// JavaScript does not allow one.
const TREE_DROPS_OR_MOVES: [u32; 4] = [1042, 1044, 1497, 8038];

/// The codes of TypeScript 6.0.3's parser and scanner: the errors `transpileModule` reports, and
/// whose first typescript-eslint throws before it checks anything itself.
/// Not 2427 and 2457: tsc's parser raises them only for a missing name, oxc only for a reserved
/// one, which tsc's checker reports.
pub(crate) const TYPESCRIPT_PARSER_CODES: [u32; 139] = [
    1002, 1003, 1005, 1007, 1010, 1011, 1012, 1034, 1068, 1069, 1109, 1110, 1121, 1124, 1125, 1126,
    1127, 1128, 1129, 1130, 1131, 1132, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1142, 1144, 1145,
    1146, 1160, 1161, 1177, 1178, 1179, 1180, 1181, 1198, 1199, 1209, 1223, 1228, 1260, 1351, 1352,
    1353, 1357, 1359, 1369, 1381, 1382, 1385, 1386, 1387, 1388, 1389, 1390, 1433, 1434, 1435, 1436,
    1437, 1438, 1439, 1440, 1441, 1442, 1443, 1472, 1477, 1478, 1487, 1488, 1489, 1490, 1499, 1500,
    1501, 1502, 1503, 1504, 1505, 1506, 1507, 1508, 1509, 1510, 1511, 1512, 1513, 1514, 1515, 1516,
    1517, 1518, 1519, 1520, 1521, 1522, 1523, 1524, 1525, 1526, 1527, 1528, 1529, 1530, 1531, 1532,
    1533, 1534, 1535, 1536, 1537, 1538, 2657, 2754, 2809, 2819, 6188, 6189, 8033, 8034, 8039,
    17002, 17006, 17007, 17008, 17014, 17015, 17021, 18009, 18016, 18026, 18029, 18030,
];

mod acorn_rejection;
pub(crate) use acorn_rejection::{
    Heads, acorn_stop, arrow_around_this, arrow_head, lexer_failure, reported, shorter_number,
};
mod locator;
pub use locator::arrow::ReadHead;
pub(crate) use locator::arrow::{AcornStop, ArrowHead};
mod readers;
mod unreserved;
pub(crate) use unreserved::{Unreserved, UnreservedWords};
mod typescript_eslint;
mod word;

pub use readers::{
    Reader, babel_typescript_throws, function_as_body, in_pattern, typescript_estree_throws,
};
pub(crate) use typescript_eslint::typescript_eslint_at;
pub use typescript_eslint::{
    TYPESCRIPT_ESLINT_UNCHECKED, typescript_eslint_check, typescript_eslint_error,
};

#[cfg(test)]
mod tests;
