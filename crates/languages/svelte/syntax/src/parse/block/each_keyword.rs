//! The `as` an `{#each}` block goes on from where its expression does not parse.

use oxc_parser::Kind;

use super::super::Parser;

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
        let mut ends = refused.filter(|&(kind, at)| {
            // A `|` and a `&` after the `as` are the type's.
            let is_type = matches!(kind, Kind::Pipe | Kind::Amp);
            let ends =
                ends_operand(kind) || (!is_type && precedence(kind).is_some_and(|it| it <= around));
            ends && keyword.is_some_and(|keyword| keyword < at && at < failed)
        });
        let keyword = keyword.filter(|_| !ends.any(|(_, at)| parses(at)));
        if keyword.is_none() && self.loose() {
            // The loose parser keeps the comments of the whole expression.
            self.position = start;
            drop(self.read_strict_expression());
        }
        keyword.map(|at| at as usize)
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
