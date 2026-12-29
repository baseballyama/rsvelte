//! The `as` an `{#each}` block goes on from where its expression does not parse.

use oxc_parser::Kind;

use super::super::Parser;
use super::super::tag::declarator::is_only_in_values;

impl Parser<'_, '_> {
    /// The offset of the `as` the expression at `start` ends before, though the parser refused it.
    ///
    /// Upstream ends it before the last `as` with an operand whose right side, with every operator
    /// after it that binds tighter than the one before it, does not parse. `{#each x as { y = z }}`
    /// goes on from the `as`. In `{#each x as T, y +}` that side parses, and the error, at
    /// `failed`, is after it. `mark` is what was read before the expression.
    #[cold]
    pub(super) fn each_keyword(&mut self, start: usize, mark: usize, failed: u32) -> Option<usize> {
        let source_type = self.source_type();
        let refused = self.builder.refused_tokens();
        let keywords = refused.clone().filter(|(kind, _)| *kind == Kind::As);
        let mut keywords: Vec<_> = keywords.map(|(_, at)| at).collect();
        if keywords.is_empty() {
            return None;
        }
        let mut parses = |end: u32| {
            let read = (self.builder).read_expression_before(start as u32, end, source_type);
            self.builder.rewind(mark);
            read.is_ok()
        };
        let keyword = loop {
            let Some(keyword) = keywords.pop() else {
                break None;
            };
            if parses(keyword) {
                break Some(keyword);
            }
        };
        let before = (refused.clone()).take_while(|&(_, at)| Some(at) != keyword);
        let around = before.fold(0, |around, (kind, _)| {
            if ends_operand(kind) {
                0
            } else {
                precedence(kind).unwrap_or(around)
            }
        });
        // What does not parse up to the first of them does not up to a later one either.
        let end = keyword.and_then(|keyword| {
            let mut after = AfterKeyword::new(around);
            let mut tokens = refused.skip_while(|&(_, at)| at <= keyword);
            tokens.find(|&(kind, at)| at < failed && after.ends_at(kind))
        });
        let keyword = keyword.filter(|_| !end.is_some_and(|(_, at)| parses(at)));
        if keyword.is_none() && self.loose() {
            // The loose parser keeps the comments of the whole expression.
            self.position = start;
            drop(self.read_strict_expression());
        }
        keyword.map(|at| at as usize)
    }
}

/// The tokens after an `as`, for where its right side ends.
struct AfterKeyword {
    /// How tightly the operator before its operand binds.
    around: u8,
    /// How many angle brackets of the type are open.
    angles: usize,
    in_type: bool,
}

impl AfterKeyword {
    const fn new(around: u8) -> Self {
        Self {
            around,
            angles: 0,
            in_type: true,
        }
    }

    /// Whether the right side ends before the next token, of `kind`.
    fn ends_at(&mut self, kind: Kind) -> bool {
        match kind {
            Kind::LAngle if self.in_type => self.angles += 1,
            Kind::RAngle => self.angles = self.angles.saturating_sub(1),
            Kind::ShiftRight => self.angles = self.angles.saturating_sub(2),
            Kind::ShiftRight3 => self.angles = self.angles.saturating_sub(3),
            _ => {}
        }
        if self.angles > 0 {
            return false;
        }
        self.in_type &= !is_only_in_values(kind);
        // A `|` and a `&` are the type's.
        let is_type = matches!(kind, Kind::Pipe | Kind::Amp);
        ends_operand(kind) || !is_type && precedence(kind).is_some_and(|it| it <= self.around)
    }
}

/// Whether what comes before the token is no operand of what comes after it.
const fn ends_operand(kind: Kind) -> bool {
    matches!(kind, Kind::Comma | Kind::Question | Kind::Colon) || kind.is_assignment_operator()
}

/// How tightly an operator that binds less than `as` does.
const fn precedence(kind: Kind) -> Option<u8> {
    match kind {
        Kind::Pipe2 | Kind::Question2 => Some(1),
        Kind::Amp2 => Some(2),
        Kind::Pipe => Some(3),
        Kind::Caret => Some(4),
        Kind::Amp => Some(5),
        Kind::Eq2 | Kind::Neq | Kind::Eq3 | Kind::Neq2 => Some(6),
        _ => None,
    }
}
