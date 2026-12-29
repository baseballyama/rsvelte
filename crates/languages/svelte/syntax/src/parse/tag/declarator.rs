//! Where an arrow's head stands in a declaration that does not parse.

use oxc_parser::Kind;
use rsvelte_typescript_tree::AcornHead;

use super::super::Parser;

/// What the tokens after the last `=` are in.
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

impl Parser<'_, '_> {
    /// Whether `head` is in a declarator's value, in the declaration at `start` that did not parse:
    /// after `const f = x, async`, a `<` ends no name.
    pub(super) fn is_in_value(&mut self, start: u32, head: AcornHead) -> bool {
        // That comma ends the declarator too.
        if head.is_split {
            return false;
        }
        let tokens = (self.builder.refused_tokens()).take_while(|&(_, at)| at < head.start);
        let equals = tokens.clone().filter(|&(kind, _)| kind == Kind::Eq).last();
        let Some((_, equals)) = equals else {
            return true;
        };
        let after = tokens.clone().skip_while(|&(_, at)| at <= equals);
        let place = after.fold(Place::Value, |place, (kind, _)| place.after(kind));
        let mut names = tokens.take_while(|&(_, at)| at < equals);
        place == Place::Value
            && (names.clone().all(|(kind, _)| kind != Kind::Comma)
                || !self.lacks_value(start, equals, &mut names))
    }

    /// Whether a declarator before the one whose `=` is at `equals` has no value, but needs one.
    fn lacks_value(
        &mut self,
        start: u32,
        equals: u32,
        tokens: &mut impl Iterator<Item = (Kind, u32)>,
    ) -> bool {
        let mark = self.builder.mark();
        let source_type = self.source_type();
        let read = (self.builder).read_statement_before(start, equals, source_type);
        self.builder.rewind(mark);
        // oxc reports the first declarator without a value, which is the last one at the latest.
        let Err(error) = read else {
            return false;
        };
        let name = error.diagnostic.span.start_offset;
        let mut angles = 0_usize;
        tokens.skip_while(|&(_, at)| at < name).any(|(kind, _)| {
            match kind {
                Kind::LAngle => angles += 1,
                Kind::RAngle => angles = angles.saturating_sub(1),
                Kind::ShiftRight => angles = angles.saturating_sub(2),
                Kind::ShiftRight3 => angles = angles.saturating_sub(3),
                _ => {}
            }
            angles == 0 && kind == Kind::Comma
        })
    }
}
