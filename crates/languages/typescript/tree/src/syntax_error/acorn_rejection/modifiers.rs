//! The modifiers of a class member or a parameter, as the reader of a TypeScript part reads them:
//! acorn-typescript checks a few of oxc's rules, and an erasure removes TypeScript's modifiers
//! before acorn reads what is left.

use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::{Kind, Token};

use super::super::locator::{Find, Locator, Of};
use crate::TypeScriptReader;

/// Whether `reader` reads the modifiers oxc rejects with `error`, whose code is `number`, without
/// failing, in the part whose tokens are `tokens` and whose tree `visit` walks.
pub(crate) fn accepted(
    error: &OxcDiagnostic,
    number: &str,
    reader: TypeScriptReader,
    tokens: &[Token],
    visit: impl FnOnce(&mut Locator),
) -> bool {
    let rules: &[&str] = match reader {
        // The order and the pairs oxc checks; acorn-typescript checks fewer.
        TypeScriptReader::AcornTypescript => &["1029", "1243"],
        // tsc's checker raises these, and its emit drops the TypeScript modifiers they are about.
        TypeScriptReader::Erasing => &[
            "1024", "1028", "1029", "1030", "1090", "1243", "1248", "1274", "18010", "18019",
        ],
    };
    let Some(label) = error.labels.first() else {
        return false;
    };
    if !rules.contains(&number) {
        return false;
    }
    let at = label.offset();
    let mut locator = Locator::new(at, at + label.len(), Find::Head);
    visit(&mut locator);
    let Some(head) = locator.head else {
        return false;
    };
    let first = tokens.partition_point(|token| token.start() < head.span.start);
    let last = tokens.partition_point(|token| token.start() < head.span.end);
    let mut words = tokens[first..last]
        .iter()
        .map(Token::kind)
        .collect::<Vec<_>>();
    // A computed name's span leaves out its bracket.
    if words.last() == Some(&Kind::LBrack) {
        words.pop();
    }
    match reader {
        TypeScriptReader::AcornTypescript => {
            head.of != Of::Parameter && acorn_typescript(&words, head.of)
        }
        TypeScriptReader::Erasing => {
            words.retain(|kind| !is_typescript(*kind));
            let words = match head.of {
                Of::Parameter => return words.is_empty(),
                _ => words.strip_prefix(&[Kind::Static]).unwrap_or(&words),
            };
            is_javascript_head(words, head.of)
        }
    }
}

/// Whether a modifier is TypeScript's own, which an erasure removes.
const fn is_typescript(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Public
            | Kind::Private
            | Kind::Protected
            | Kind::Readonly
            | Kind::Override
            | Kind::Abstract
            | Kind::Declare
            | Kind::In
            | Kind::Out
            | Kind::Const
    )
}

/// Whether acorn reads `words` before the name of a class member that is `of`, after `static`:
/// a method's `async` and `*`, `*` alone, `get` or `set`, and nothing before a field's.
const fn is_javascript_head(words: &[Kind], of: Of) -> bool {
    match of {
        Of::Method => matches!(
            words,
            [] | [Kind::Async | Kind::Star | Kind::Get | Kind::Set] | [Kind::Async, Kind::Star]
        ),
        Of::Field | Of::Parameter => words.is_empty(),
    }
}

/// Whether acorn-typescript's `parseClassElement` reads `words` before a class member's name: its
/// `tsParseModifiers`, which checks its own order and pairs, then acorn's own words.
fn acorn_typescript(words: &[Kind], of: Of) -> bool {
    let read = words
        .iter()
        .take_while(|kind| is_acorn_typescript_modifier(**kind));
    let mut seen: Vec<Kind> = Vec::new();
    for &kind in read {
        if seen.contains(&kind) || violates(kind, &seen) {
            return false;
        }
        seen.push(kind);
    }
    is_javascript_head(&words[seen.len()..], of)
}

/// The modifiers `parseClassElement` asks `tsParseModifiers` for.
const fn is_acorn_typescript_modifier(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Declare
            | Kind::Private
            | Kind::Public
            | Kind::Protected
            | Kind::Accessor
            | Kind::Override
            | Kind::Abstract
            | Kind::Readonly
            | Kind::Static
    )
}

/// Whether `tsParseModifiers` raises at `kind` after `seen`: an accessibility after another or
/// after a modifier it must precede, or a pair out of order or that it does not allow.
fn violates(kind: Kind, seen: &[Kind]) -> bool {
    let accessibility =
        |kind: &Kind| matches!(kind, Kind::Public | Kind::Private | Kind::Protected);
    let after = |others: &[Kind]| others.iter().any(|other| seen.contains(other));
    let pair = |first: Kind, second: Kind| {
        (kind == first && seen.contains(&second)) || (kind == second && seen.contains(&first))
    };
    match kind {
        _ if accessibility(&kind) => {
            seen.iter().any(accessibility)
                || after(&[Kind::Override, Kind::Static, Kind::Readonly, Kind::Accessor])
        }
        Kind::Accessor => {
            pair(Kind::Accessor, Kind::Readonly) || pair(Kind::Accessor, Kind::Override)
        }
        _ => {
            (kind == Kind::Static && after(&[Kind::Readonly, Kind::Override]))
                || (kind == Kind::Override && after(&[Kind::Readonly]))
                || (kind == Kind::Abstract && after(&[Kind::Override]))
                || pair(Kind::Declare, Kind::Override)
                || pair(Kind::Static, Kind::Abstract)
        }
    }
}

#[cfg(test)]
mod tests;
