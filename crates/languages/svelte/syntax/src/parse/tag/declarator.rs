//! Where an arrow's head stands in a declaration that does not parse.

use oxc_parser::Kind;
use rsvelte_typescript_tree::AcornHead;

/// What the tokens read so far are in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Value,
    /// After a comma, which may be one in type arguments.
    Comma,
    /// After a comma and a name or a pattern.
    Name,
    /// In the type of a name after a comma.
    Annotation,
    /// After a name and an operator, which no type arguments have.
    Failed,
}

impl Place {
    const fn after(self, kind: Kind) -> Self {
        match (self, kind) {
            (Self::Failed, _) => Self::Failed,
            (_, Kind::Eq) => Self::Value,
            (Self::Annotation, _) | (Self::Name, Kind::Colon) => Self::Annotation,
            (_, Kind::Comma) => Self::Comma,
            (Self::Comma, Kind::LCurly | Kind::LBrack)
            | (Self::Name, Kind::Bang | Kind::Dot | Kind::LBrack) => Self::Name,
            (Self::Comma, kind) if kind.is_identifier() => Self::Name,
            (Self::Name, kind) if is_only_in_values(kind) => Self::Failed,
            _ => Self::Value,
        }
    }
}

/// Whether the operator is one no type has.
pub(in crate::parse) const fn is_only_in_values(kind: Kind) -> bool {
    let is_in_types = matches!(
        kind,
        Kind::LAngle | Kind::RAngle | Kind::ShiftRight | Kind::ShiftRight3 | Kind::Pipe | Kind::Amp
    );
    kind.is_logical_operator() || kind.is_binary_operator() && !is_in_types
}

/// Whether `head` is in a declarator's value, in the declaration of `tokens` that does not parse:
/// after `const f = x, async`, a `<` ends no name.
pub(super) fn is_in_value(tokens: impl Iterator<Item = (Kind, u32)>, head: AcornHead) -> bool {
    // That comma ends the declarator too.
    if head.is_split {
        return false;
    }
    let before = tokens.take_while(|&(_, at)| at < head.start);
    before.fold(Place::Value, |place, (kind, _)| place.after(kind)) == Place::Value
}
