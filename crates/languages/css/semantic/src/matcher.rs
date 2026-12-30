//! Selector matching against an element model owned by the embedding language.

use std::hash::Hash;

use rsvelte_stylesheet_syntax::syntax_tree::{
    AttributeOperator, Combinator, ComplexSelector, RelativeSelector, RuleIdentifier, Simple,
};
use rustc_hash::FxHashMap;

mod global;
use global::{all_reach_outside, is_outer_global};
pub use global::{is_explicitly_global, is_global, is_unscoped_pseudo_class, reaches_outside};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Match {
    Yes,
    No,
    /// Depends on runtime values (a dynamic `class`, an unknown tag); counts as a match.
    Maybe,
}

pub trait Element: Copy {
    type Key: Copy + Eq + Hash;
    fn key(&self) -> Self::Key;
    fn text<'a>(
        &'a self,
        source: &'a str,
        span: rsvelte_kernel::source::positions::Span,
    ) -> &'a str {
        span.text(source)
    }
    /// Whether a sibling may come from another component.
    fn unknown_sibling(&self, adjacent: bool) -> bool;
    /// Whether an `&` that stands for `rule` can select the element.
    fn nesting(&self, rule: RuleIdentifier) -> bool;
    /// Whether a selector of `rule` can select an element outside the component.
    fn rule_reaches_outside(&self, rule: RuleIdentifier) -> bool;
    /// Whether the rule of `selector`, or one around it, names an element outside the component.
    /// Svelte then lets a `:has(...)` in the rule select the element that holds it.
    fn rule_names_outside(&self, selector: u32) -> bool;
    /// `None` when the tag is only known at runtime.
    fn tag_name(&self) -> Option<&str>;
    fn class(&self, name: &str) -> Match;
    fn identifier(&self, name: &str) -> Match;
    fn attribute(&self, name: &str) -> Match;
    fn attribute_matches(
        &self,
        name: &str,
        _operator: AttributeOperator,
        _value: &str,
        _insensitive: Option<bool>,
    ) -> Match {
        match self.attribute(name) {
            Match::No => Match::No,
            _ => Match::Maybe,
        }
    }
    /// The element that encloses this one in the source.
    fn parent(&self) -> Option<Self>;
    fn parents(&self) -> impl Iterator<Item = Self>;
    fn ancestors(&self) -> impl Iterator<Item = Self>;
    fn children(&self) -> impl Iterator<Item = Self>;
    fn descendants(&self) -> impl Iterator<Item = Self>;
    fn previous_siblings(&self, adjacent: bool) -> impl Iterator<Item = Self>;
    fn following_siblings(&self, adjacent: bool) -> impl Iterator<Item = Self>;
}

/// What a match records: the elements and compounds it scopes and the selectors it uses.
pub trait Marks<E> {
    fn element(&mut self, element: E);
    fn compound(&mut self, relative: &RelativeSelector);
    /// The argument `selector` of a pseudo-class, or a whole selector, matched an element.
    fn used(&mut self, selector: u32);
}

/// The marks of a match that only asks.
struct Unmarked;

impl<E> Marks<E> for Unmarked {
    fn element(&mut self, _: E) {}

    fn compound(&mut self, _: &RelativeSelector) {}

    fn used(&mut self, _: u32) {}
}

/// Whether an element fits the compound of an id and all that the selector asks for from there.
///
/// The answer and its marks depend on nothing else, so each pair is matched once, and once more to
/// mark the elements.
pub type Reached<E> = FxHashMap<(u32, <E as Element>::Key), Fit>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    No,
    /// It does not fit, and what its arguments hold is marked for a selector that is taken to
    /// match.
    Assumed,
    /// It fits, and the elements that make it fit are not marked yet.
    Tentative,
    Marked,
}

/// Whether `selector` can select `el` (a [`Match::Maybe`] anywhere counts as yes).
pub fn matches<E: Element>(source_text: &str, selector: &ComplexSelector, el: E) -> bool {
    Matcher::new(
        source_text,
        selector,
        Unmarked,
        &mut Reached::<E>::default(),
        true,
    )
    .selects(selector, el)
}

/// Matches `selector` against each of `elements` and records what it selects. `reached` only lends
/// its room: no two selectors share a compound.
pub fn record<E: Element>(
    source_text: &str,
    selector: &ComplexSelector,
    elements: impl Iterator<Item = E>,
    marks: impl Marks<E>,
    reached: &mut Reached<E>,
) {
    reached.clear();
    let mut matcher = Matcher::new(source_text, selector, marks, reached, false);
    for element in elements {
        matcher.selects(selector, element);
    }
}

/// The side of a compound that its complex selector goes on to.
#[derive(Clone, Copy)]
enum Direction {
    /// From the subject to what comes before it.
    Backward,
    /// From the first compound of a `:has(...)` argument to what comes after it.
    Forward,
}

/// Matches selectors as Svelte does: it marks what a compound's arguments select while it tests the
/// compound, so an argument it never comes to stays unused.
struct Matcher<'a, E: Element, M> {
    source: &'a str,
    /// The rule's selector that the match is for.
    selector: u32,
    marks: M,
    reached: &'a mut Reached<E>,
    /// The match is inside an argument of a compound that the element may still miss, so it marks
    /// no element. Svelte marks them, and gives its class to elements that no selector matches.
    /// A match that only asks is so from the start.
    tentative: bool,
}

impl<'a, E: Element, M: Marks<E>> Matcher<'a, E, M> {
    const fn new(
        source: &'a str,
        selector: &ComplexSelector,
        marks: M,
        reached: &'a mut Reached<E>,
        tentative: bool,
    ) -> Self {
        Self {
            source,
            selector: selector.id,
            marks,
            reached,
            tentative,
        }
    }

    /// Whether `selector`, one of a rule or an argument, selects `el`.
    fn selects(&mut self, selector: &ComplexSelector, el: E) -> bool {
        let parts = scoping(self.source, &selector.parts);
        let matched = parts.is_empty()
            || if selector.id == self.selector {
                self.fits(parts, el, Direction::Backward)
            } else {
                self.reach(parts, el, Direction::Backward)
            };
        if matched {
            self.marks.used(selector.id);
        }
        matched
    }

    /// [`Self::fits`] for an element that the match may come to more than once.
    fn reach(&mut self, parts: &[RelativeSelector], el: E, direction: Direction) -> bool {
        let next = direction.next(parts).0;
        if parts.len() == 1 && !next.simple.iter().any(Simple::holds_selectors) {
            return self.fits(parts, el, direction);
        }
        let key = (next.id, el.key());
        match self.reached.get(&key) {
            Some(Fit::No | Fit::Assumed) => return false,
            Some(Fit::Marked) => return true,
            Some(Fit::Tentative) if self.tentative => return true,
            _ => {}
        }
        let matched = self.fits(parts, el, direction);
        let fit = match (matched, self.tentative) {
            (false, _) => Fit::No,
            (true, true) => Fit::Tentative,
            (true, false) => Fit::Marked,
        };
        self.reached.insert(key, fit);
        matched
    }

    fn mark(&mut self, el: E) {
        if !self.tentative {
            self.marks.element(el);
        }
    }

    /// Whether `el` fits the next of `parts` and the elements around it fit the others.
    fn fits(&mut self, parts: &[RelativeSelector], el: E, direction: Direction) -> bool {
        let (next, rest) = direction.next(parts);
        let nests = next.simple.iter().any(Simple::holds_selectors);
        let matched = self.tries(next, el)
            && match direction {
                Direction::Backward => self.before(next, rest, el),
                Direction::Forward => rest.is_empty() || self.after(rest, el),
            };
        if matched {
            if nests && !self.tentative {
                self.compound(next, el);
            }
            self.mark(el);
            if !is_outer_global(self.source, next) {
                self.marks.compound(next);
            }
        }
        matched
    }

    /// [`Self::compound`] without the marks of its arguments, which `el` may still miss.
    fn tries(&mut self, relative: &RelativeSelector, el: E) -> bool {
        let tentative = self.tentative;
        self.tentative |= relative.simple.iter().any(Simple::holds_selectors);
        let fits = self.compound(relative, el);
        self.tentative = tentative;
        fits
    }

    /// Whether `rest`, the compounds before `last`, fit the elements that its combinator leads to
    /// from `el`, or elements outside the component.
    fn before(&mut self, last: &RelativeSelector, rest: &[RelativeSelector], el: E) -> bool {
        if rest.is_empty() {
            return last.parent_rule.is_none_or(|rule| {
                !last.implicit_parent || self.parent_rule(el, rule, last.combinator)
            });
        }
        let combinator = last
            .combinator
            .expect("every compound after the first has a combinator");
        // Table layout decides a cell's column, so Svelte matches it without the column's selector.
        if combinator == Combinator::Column {
            return true;
        }
        let mut found = false;
        each_before(combinator, el, |at| {
            found |= self.reach(rest, at, Direction::Backward);
        });
        found || leads_outside(combinator, el) && all_outside(self.source, rest, el)
    }

    /// Whether `parts` fit the elements that the combinator of the first leads to from `el`.
    fn after(&mut self, parts: &[RelativeSelector], el: E) -> bool {
        let mut found = false;
        match parts[0].combinator.unwrap_or(Combinator::Descendant) {
            Combinator::Child => {
                for at in el.children() {
                    found |= self.reach(parts, at, Direction::Forward);
                }
            }
            Combinator::Descendant => {
                for at in el.descendants() {
                    found |= self.reach(parts, at, Direction::Forward);
                }
            }
            combinator @ (Combinator::NextSibling | Combinator::SubsequentSibling) => {
                for at in el.following_siblings(combinator == Combinator::NextSibling) {
                    found |= self.reach(parts, at, Direction::Forward);
                }
            }
            Combinator::Column => return true,
        }
        found
    }

    /// Whether the parent rule matches where Svelte's implicit `&` puts it, scoping each element it
    /// matches there.
    fn parent_rule(&mut self, el: E, rule: RuleIdentifier, combinator: Option<Combinator>) -> bool {
        let combinator = combinator.unwrap_or(Combinator::Descendant);
        if combinator == Combinator::Column {
            return true;
        }
        let mut matched = false;
        each_before(combinator, el, |candidate| {
            if candidate.nesting(rule) {
                self.mark(candidate);
                matched = true;
            }
        });
        matched || leads_outside(combinator, el) && el.rule_reaches_outside(rule)
    }

    /// Whether `el` satisfies each selector of a compound, up to the first that it does not.
    fn compound(&mut self, relative: &RelativeSelector, el: E) -> bool {
        let source = self.source;
        if relative.global {
            return true;
        }
        let first = relative.simple.first();
        if let Simple::PseudoClass {
            arguments: Some(_),
            selectors,
            ..
        } = first
            && relative.simple.len() == 1
            && first.is_pseudo(source, &["global"])
        {
            return (selectors.first()).is_some_and(|selector| self.selects(selector, el));
        }
        tested(source, relative).all(|simple| match simple {
            Simple::NamespacedType { name, .. } if el.text(source, *name) == "*" => true,
            Simple::Type(name) | Simple::NamespacedType { name, .. } => el
                .tag_name()
                .is_none_or(|tag| tag.eq_ignore_ascii_case(el.text(source, *name))),
            Simple::Universal(_) | Simple::Nth(_) | Simple::PseudoElement { .. } => true,
            Simple::Nesting(_) => relative.parent_rule.is_none_or(|rule| el.nesting(rule)),
            Simple::Class { name, .. } => el.class(el.text(source, *name)) != Match::No,
            Simple::Identifier { name, .. } => el.identifier(el.text(source, *name)) != Match::No,
            Simple::Attribute {
                name,
                matcher,
                insensitive,
                ..
            } => {
                let name = el.text(source, *name);
                let matched = matcher.as_ref().map_or_else(
                    || el.attribute(name),
                    |matcher| {
                        let value = el.text(source, matcher.value);
                        el.attribute_matches(name, matcher.operator, value, *insensitive)
                    },
                );
                matched != Match::No
            }
            Simple::PseudoClass {
                name, selectors, ..
            } => match el.text(source, *name) {
                "is" | "where" => {
                    let mut found = false;
                    for selector in selectors {
                        found |= self.selects(selector, el) || self.assume(selector, el);
                    }
                    found
                }
                "has" => {
                    let from_outside = has_from_outside(source, relative, el);
                    let mut found = false;
                    for selector in selectors {
                        found |= self.has(selector, el, from_outside);
                    }
                    found
                }
                "not" => {
                    self.not(selectors, el);
                    true
                }
                // No element of a component is the root or the shadow host.
                "root" | "host" => false,
                _ => true,
            },
        })
    }

    /// In `a :is(b c)`, `b` may be around `a`, which Svelte cannot tell. It takes an argument of
    /// more than one compound as used, and scopes the compounds.
    fn assume(&mut self, selector: &ComplexSelector, el: E) -> bool {
        if selector.parts.len() == 1 {
            return false;
        }
        self.marks.used(selector.id);
        let parts = scoping(self.source, &selector.parts);
        for relative in parts {
            self.marks.compound(relative);
        }
        if !self.tentative {
            self.assume_arguments(parts, el);
        }
        true
    }

    /// Marks what the arguments in `parts` select, as far back from `el` as the compounds fit. The
    /// rule stays for a match that Svelte cannot see, which needs those elements to be scoped.
    fn assume_arguments(&mut self, parts: &[RelativeSelector], el: E) {
        let Some((last, rest)) = parts.split_last() else {
            return;
        };
        let mut simple = parts.iter().flat_map(|part| &part.simple);
        if !simple.any(Simple::holds_selectors)
            || self.reached.insert((last.id, el.key()), Fit::Assumed) == Some(Fit::Assumed)
            || !self.tries(last, el)
        {
            return;
        }
        if last.simple.iter().any(Simple::holds_selectors) {
            self.compound(last, el);
        }
        if let Some(combinator) = last.combinator {
            each_before(combinator, el, |at| self.assume_arguments(rest, at));
        }
    }

    /// A `:not` uses all that it holds. Svelte cannot tell whether an argument of more than one
    /// compound matches, so it scopes the compounds, the element and each element around it.
    fn not(&mut self, selectors: &[ComplexSelector], el: E) {
        for selector in selectors {
            self.use_all(selector);
            if selector.parts.len() == 1 {
                continue;
            }
            for relative in scoping(self.source, &selector.parts) {
                self.marks.compound(relative);
            }
            for at in std::iter::successors(Some(el), E::parent) {
                self.mark(at);
            }
        }
    }

    fn use_all(&mut self, selector: &ComplexSelector) {
        self.marks.used(selector.id);
        for simple in selector.parts.iter().flat_map(|part| &part.simple) {
            if let Simple::PseudoClass { selectors, .. } = simple {
                for selector in selectors {
                    self.use_all(selector);
                }
            }
        }
    }

    /// Whether the argument `selector` of a `:has(...)` on `el` selects an element. `from_outside`
    /// tells whether the `:has(...)` may be on an element outside the component instead.
    fn has(&mut self, selector: &ComplexSelector, el: E, from_outside: bool) -> bool {
        let parts = scoping(self.source, &selector.parts);
        let found = if parts.is_empty() {
            true
        } else {
            let itself = (from_outside || el.rule_names_outside(self.selector))
                && self.reach(parts, el, Direction::Forward);
            let inside = self.after(parts, el);
            let after_outside = self.has_after_outside(parts, el, from_outside);
            // Svelte matches the argument from a `*` that it puts on `el`.
            if inside || after_outside {
                self.mark(el);
            }
            itself || inside || after_outside
        };
        if found {
            self.marks.used(selector.id);
        }
        found
    }

    /// Whether elements outside the component can fit the first of `parts`, and elements that `el`
    /// leads to, or `el` for a `:has(...)` outside, the others.
    fn has_after_outside(&mut self, parts: &[RelativeSelector], el: E, from_outside: bool) -> bool {
        let mut found = false;
        for start in 1..parts.len() {
            if !all_outside(self.source, &parts[..start], el) {
                break;
            }
            let rest = &parts[start..];
            let combinator = rest[0]
                .combinator
                .expect("every compound after the first has a combinator");
            let mut visit = |at: E| {
                if leads_outside(combinator, at) {
                    found |= self.reach(rest, at, Direction::Forward);
                }
            };
            if from_outside {
                visit(el);
            }
            match parts[0].combinator {
                Some(leading @ (Combinator::NextSibling | Combinator::SubsequentSibling)) => {
                    for at in el.following_siblings(leading == Combinator::NextSibling) {
                        visit(at);
                        at.descendants().for_each(&mut visit);
                    }
                }
                _ => el.descendants().for_each(visit),
            }
        }
        found
    }
}

impl Direction {
    const fn next(self, parts: &[RelativeSelector]) -> (&RelativeSelector, &[RelativeSelector]) {
        match self {
            Self::Backward => parts.split_last(),
            Self::Forward => parts.split_first(),
        }
        .expect("a selector goes on to a compound")
    }
}

/// Visits the elements that `combinator` leads back to from `el`; a column has none.
fn each_before<E: Element>(combinator: Combinator, el: E, visit: impl FnMut(E)) {
    match combinator {
        Combinator::Child => el.parents().for_each(visit),
        Combinator::Descendant => el.ancestors().for_each(visit),
        Combinator::NextSibling | Combinator::SubsequentSibling => el
            .previous_siblings(combinator == Combinator::NextSibling)
            .for_each(visit),
        Combinator::Column => {}
    }
}

/// The compounds up to the last that scopes an element. Svelte drops the global ones after it.
fn scoping<'a>(source: &str, parts: &'a [RelativeSelector]) -> &'a [RelativeSelector] {
    let end = parts.iter().rposition(|part| !is_global(source, part));
    &parts[..end.map_or(0, |last| last + 1)]
}

/// Whether `combinator` can lead from `el` back to an element outside the component.
fn leads_outside<E: Element>(combinator: Combinator, el: E) -> bool {
    match combinator {
        Combinator::Descendant | Combinator::Column => true,
        Combinator::Child => el.parents().next().is_none(),
        Combinator::NextSibling | Combinator::SubsequentSibling => {
            el.parent().is_none() || el.unknown_sibling(combinator == Combinator::NextSibling)
        }
    }
}

/// Whether `parts`, the first compounds of a selector, can all select elements outside the
/// component, with the parent rule where an implicit `&` comes before them.
fn all_outside<E: Element>(source: &str, parts: &[RelativeSelector], el: E) -> bool {
    let rule_reaches = |rule| el.rule_reaches_outside(rule);
    parts
        .iter()
        .all(|part| reaches_outside(source, part, &rule_reaches))
        && parts
            .first()
            .filter(|first| first.implicit_parent)
            .and_then(|first| first.parent_rule)
            .is_none_or(rule_reaches)
}

/// The selectors of a compound that Svelte tests against an element: of `:root.a:has(b)`, only the
/// `:has(...)`.
pub fn tested<'a>(
    source_text: &'a str,
    rel: &'a RelativeSelector,
) -> impl Iterator<Item = &'a Simple> {
    let holds = |name| (rel.simple.iter()).any(|s| s.is_pseudo(source_text, &[name]));
    let only_has = holds("root") && holds("has");
    rel.simple
        .iter()
        .filter(move |s| !only_has || s.is_pseudo(source_text, &["has"]))
}

/// Whether the subject of a `:has(...)` in `rel` may be an element outside the component, so that
/// `element` itself may be what the argument selects.
fn has_from_outside<E: Element>(source: &str, rel: &RelativeSelector, element: E) -> bool {
    let rule_reaches = |rule| element.rule_reaches_outside(rule);
    let subject = (rel.simple.iter()).filter(|s| !s.is_pseudo(source, &["has"]));
    rel.simple
        .first()
        .is_pseudo(source, &["global", "root", "host"])
        || rel.parent_rule.is_some_and(rule_reaches)
        || all_reach_outside(source, rel, subject, &rule_reaches)
}
