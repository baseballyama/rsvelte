//! The modifiers of a class member or a parameter, as the reader of a TypeScript part reads them:
//! acorn-typescript checks a few of oxc's rules, and an erasure removes TypeScript's modifiers
//! before acorn reads what is left.

use std::cell::OnceCell;

use oxc_parser::{Kind, Token};

use super::super::locator::{Find, Head, Locator, Of};
use crate::TypeScriptReader;

/// The tokens of a part, and the heads of its class members and parameters, which one walk finds
/// when an error first needs them, so that a part with many errors is walked once.
pub(crate) struct Heads<'t> {
    tokens: &'t [Token],
    /// Whether the part is TypeScript, whose modifiers a reader reads past oxc's rules.
    typescript: bool,
    found: OnceCell<Vec<Head>>,
}

impl<'t> Heads<'t> {
    pub(crate) const fn new(tokens: &'t [Token], typescript: bool) -> Self {
        Self {
            tokens,
            typescript,
            found: OnceCell::new(),
        }
    }

    /// Whether acorn-typescript reads the word at `at`, in the head from `head` of a method with
    /// type parameters, as a modifier: only before `async`, `*`, `get` or `set`, after which it
    /// is the method's name, and only where no `static` in the head ends its line, since acorn
    /// then reads that `static` as a field.
    pub(super) fn modifier_at(&self, head: u32, at: u32) -> bool {
        let tokens = &self.tokens[self.tokens.partition_point(|token| token.start() < head)..];
        let at = tokens.partition_point(|token| token.start() < at);
        // The `<` that opens the type parameters ends the head and the name.
        let Some(end) = (tokens[at..].iter()).position(|token| token.kind() == Kind::LAngle) else {
            return false;
        };
        let named = |token: &Token| {
            matches!(
                token.kind(),
                Kind::Async | Kind::Star | Kind::Get | Kind::Set
            )
        };
        let ends_line = |pair: &[Token]| pair[0].kind() == Kind::Static && pair[1].is_on_new_line();
        !tokens[..at].iter().any(named) && !tokens[..=at + end].windows(2).any(ends_line)
    }

    /// Whether the statement at `at` is `export default class` or `export default abstract class`.
    pub(super) fn default_class_at(&self, at: u32) -> bool {
        let index = self.tokens.partition_point(|token| token.start() < at);
        let kind = |offset: usize| self.tokens.get(index + offset).map(Token::kind);
        matches!(
            (kind(0), kind(1), kind(2), kind(3)),
            (
                Some(Kind::Export),
                Some(Kind::Default),
                Some(Kind::Class),
                _
            ) | (
                Some(Kind::Export),
                Some(Kind::Default),
                Some(Kind::Abstract),
                Some(Kind::Class)
            )
        )
    }

    /// The kind of the token that starts at `at`.
    pub(super) fn word_at(&self, at: u32) -> Option<Kind> {
        let index = self.tokens.partition_point(|token| token.start() < at);
        (self.tokens.get(index))
            .filter(|token| token.start() == at)
            .map(Token::kind)
    }

    /// For a host that keeps no tokens, which reads no modifiers past oxc's rules.
    pub(crate) const fn none() -> Heads<'static> {
        Heads::new(&[], false)
    }

    /// The head that holds `at`, of the tree `visit` walks.
    fn at(&self, at: u32, visit: impl FnOnce(&mut Locator)) -> Option<Head> {
        let heads = self.found.get_or_init(|| {
            let mut locator = Locator::new(0, 0, Find::Heads);
            visit(&mut locator);
            // A decorator's class comes after the member it decorates in the walk.
            let mut heads = locator.heads;
            heads.sort_unstable_by_key(|head| head.span.start);
            heads
        });
        let after = heads.partition_point(|head| head.span.start <= at);
        let head = heads[..after].last()?;
        (at < head.span.end).then_some(*head)
    }
}

/// The modifier rules of oxc that `reader` checks its own way.
pub(super) const fn rules(reader: TypeScriptReader) -> &'static [&'static str] {
    match reader {
        // The order and the pairs oxc checks; acorn-typescript checks fewer.
        TypeScriptReader::AcornTypescript => &["1029", "1090", "1243", "1275", "18019"],
        // tsc's checker raises these, and its emit drops the TypeScript modifiers they are about.
        TypeScriptReader::Erasing => &[
            "1024", "1028", "1029", "1030", "1031", "1042", "1090", "1243", "1248", "1274", "18010",
        ],
    }
}

/// Whether `reader` reads without failing the modifiers oxc rejects with an error labelled at
/// `at`, one of [`rules`], in a part whose heads are `heads` and whose tree `visit` walks.
pub(super) fn accepted(
    at: u32,
    reader: TypeScriptReader,
    heads: &Heads<'_>,
    visit: impl FnOnce(&mut Locator),
) -> bool {
    if !heads.typescript {
        return false;
    }
    let Some(head) = heads.at(at, visit) else {
        return false;
    };
    let tokens = heads.tokens;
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
            // acorn-typescript refuses an ambient field's initializer, unless the field is
            // `readonly` without a type.
            let constant = words.contains(&Kind::Readonly) && !head.typed;
            let ambient_value = head.initialized && words.contains(&Kind::Declare) && !constant;
            match head.of {
                // acorn reads a function's parameter, and an object literal's member, without
                // modifiers.
                Of::Parameter | Of::ObjectProperty | Of::ObjectMethod => false,
                Of::MethodParameter | Of::ConstructorParameter => {
                    acorn_typescript(&words, head.of, is_parameter_modifier)
                }
                _ => !ambient_value && acorn_typescript(&words, head.of, is_member_modifier),
            }
        }
        TypeScriptReader::Erasing => {
            // TypeScript's emit drops every modifier of an object literal's property, but reads
            // `default` there as the property's name unless a declaration follows it.
            if head.of == Of::ObjectProperty {
                return !words.contains(&Kind::Default);
            }
            let parameter = matches!(
                head.of,
                Of::Parameter | Of::MethodParameter | Of::ConstructorParameter
            );
            // TypeScript's emit drops every modifier of a parameter with a modifier of its own.
            if parameter && words.iter().any(|kind| is_parameter_modifier(*kind)) {
                return true;
            }
            words.retain(|kind| !is_typescript(*kind));
            if parameter {
                return words.is_empty();
            }
            // An object literal's method keeps `static`, which acorn rejects there.
            if head.of == Of::ObjectMethod {
                return is_javascript_head(&words, head.of);
            }
            let words = words.strip_prefix(&[Kind::Static]).unwrap_or(&words);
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
        Of::Method | Of::ObjectMethod => matches!(
            words,
            [] | [Kind::Async | Kind::Star | Kind::Get | Kind::Set] | [Kind::Async, Kind::Star]
        ),
        Of::Field
        | Of::Parameter
        | Of::MethodParameter
        | Of::ConstructorParameter
        | Of::ObjectProperty => words.is_empty(),
    }
}

/// Whether acorn-typescript reads `words` before a class member's name or a method parameter's
/// pattern: its `tsParseModifiers` with the modifiers `is_modifier` allows, which checks its own
/// order and pairs, then acorn's own words.
fn acorn_typescript(words: &[Kind], of: Of, is_modifier: fn(Kind) -> bool) -> bool {
    let read = words.iter().take_while(|kind| is_modifier(**kind));
    let mut seen: Vec<Kind> = Vec::new();
    for &kind in read {
        if seen.contains(&kind) || violates(kind, &seen) {
            return false;
        }
        seen.push(kind);
    }
    is_javascript_head(&words[seen.len()..], of)
}

/// The modifiers `parseAssignableListItem` asks `tsParseModifiers` for.
const fn is_parameter_modifier(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Public | Kind::Private | Kind::Protected | Kind::Override | Kind::Readonly
    )
}

/// The modifiers `parseClassElement` asks `tsParseModifiers` for.
const fn is_member_modifier(kind: Kind) -> bool {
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
