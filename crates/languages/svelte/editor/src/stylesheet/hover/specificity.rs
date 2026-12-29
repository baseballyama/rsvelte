//! A selector's specificity, as vscode-css-languageservice's selector printing counts it.

use std::ops::Add;

use rsvelte_stylesheet_syntax::nth_of_selectors;
use rsvelte_stylesheet_syntax::syntax_tree::{ComplexSelector, RelativeSelector, Simple};

use crate::stylesheet::facts;

/// The IDs, then the classes, attributes and pseudo-classes, then the elements and
/// pseudo-elements; of two, the greater is the first that differs.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Specificity {
    id: u32,
    attribute: u32,
    tag: u32,
}

impl Add for Specificity {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            id: self.id + rhs.id,
            attribute: self.attribute + rhs.attribute,
            tag: self.tag + rhs.tag,
        }
    }
}

const ID: Specificity = Specificity {
    id: 1,
    attribute: 0,
    tag: 0,
};
const ATTRIBUTE: Specificity = Specificity {
    id: 0,
    attribute: 1,
    tag: 0,
};
const TAG: Specificity = Specificity {
    id: 0,
    attribute: 0,
    tag: 1,
};

/// The specificity of `selector`: the IDs, the classes, attributes and pseudo-classes, and the
/// elements and pseudo-elements.
pub(super) fn of(selector: &ComplexSelector, text: &str) -> (u32, u32, u32) {
    let Specificity { id, attribute, tag } = complex(selector, text);
    (id, attribute, tag)
}

fn complex(selector: &ComplexSelector, text: &str) -> Specificity {
    (selector.parts.iter())
        .map(|part| compound(part, text))
        .fold(Specificity::default(), Add::add)
}

fn compound(part: &RelativeSelector, text: &str) -> Specificity {
    (part.simple.iter())
        .map(|s| simple(s, text))
        .fold(Specificity::default(), Add::add)
}

/// The most specific of `selectors`.
fn most_specific(selectors: &[ComplexSelector], text: &str) -> Specificity {
    (selectors.iter())
        .map(|s| complex(s, text))
        .max()
        .unwrap_or_default()
}

fn simple(simple: &Simple, text: &str) -> Specificity {
    match simple {
        Simple::Identifier { .. } => ID,
        Simple::Class { .. } | Simple::Attribute { .. } => ATTRIBUTE,
        Simple::Type(_) | Simple::NamespacedType { .. } => TAG,
        Simple::Universal(_) | Simple::Nesting(_) | Simple::Nth(_) => Specificity::default(),
        Simple::PseudoClass {
            span, selectors, ..
        }
        | Simple::PseudoElement {
            span, selectors, ..
        } => pseudo(simple, span.text(text), selectors, text),
    }
}

/// A pseudo-element counts as an element, `:where()` as nothing, `:not()`, `:is()` and `:has()` as
/// their most specific selector, and any other pseudo-class as a class, with the most specific
/// selector of `:host()` and `::slotted()` and of the `of` list of `:nth-child()`.
fn pseudo(
    simple: &Simple,
    spelled: &str,
    selectors: &[ComplexSelector],
    text: &str,
) -> Specificity {
    let starts = |prefix: &str| {
        spelled
            .get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    };
    if is_pseudo_element(spelled) {
        return if starts("::slotted") {
            TAG + most_specific(selectors, text)
        } else {
            TAG
        };
    }
    if starts(":where") {
        return Specificity::default();
    }
    if starts(":not") || starts(":has") || starts(":is") {
        return most_specific(selectors, text);
    }
    if starts(":host") {
        return ATTRIBUTE + most_specific(selectors, text);
    }
    if starts(":nth-child") || starts(":nth-last-child") {
        return ATTRIBUTE + nth_of(simple, text);
    }
    ATTRIBUTE
}

/// Whether the name after the colons, to its first character that is no word character or `-`,
/// is a pseudo-element's, whichever colons it has.
fn is_pseudo_element(spelled: &str) -> bool {
    let name = spelled
        .strip_prefix("::")
        .or_else(|| spelled.strip_prefix(':'))
        .unwrap_or(spelled);
    let length = name
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        .count();
    length > 0 && facts::is_pseudo_element(&format!("::{}", &name[..length]))
}

/// What the `of` list of an `:nth-child()` adds: its most specific compound. Where the server's
/// parser reads the whole argument as a selector, as where one word comes before `of`, it adds
/// that only after `n`, or `-n` before a lowercase `of`.
fn nth_of(simple: &Simple, text: &str) -> Specificity {
    let selectors = nth_of_selectors(text, simple);
    // The list's first compound starts with the `An+B` and its `of`.
    let first = selectors
        .first()
        .and_then(|selector| selector.parts.first());
    let Some(&Simple::Nth(nth)) = first.map(|part| part.simple.first()) else {
        return Specificity::default();
    };
    // The `An+B` ends with its `of`, without the whitespace Svelte reads after it.
    let nth = nth.text(text).trim_end();
    let word = nth.get(..nth.len() - 2).unwrap_or_default().trim_end();
    if is_word(word) && word != "n" && !(word == "-n" && nth.ends_with("of")) {
        return Specificity::default();
    }
    let compounds = selectors.iter().flat_map(|selector| selector.parts.iter());
    compounds
        .map(|part| compound(part, text))
        .max()
        .unwrap_or_default()
}

/// Whether `word` is one identifier, as the language service's scanner reads one.
fn is_word(word: &str) -> bool {
    let rest = word.strip_prefix('-').unwrap_or(word);
    let mut chars = rest.chars();
    let first = chars.next();
    let starts = matches!(first, Some(c) if c == '-' || c == '_' || c.is_ascii_alphabetic() || c >= '\u{80}');
    starts && chars.all(|c| c == '-' || c == '_' || c.is_ascii_alphanumeric() || c >= '\u{80}')
}
