//! Svelte's rules for which compounds a `:global` or a global-like pseudo-class leaves unscoped.

use rsvelte_stylesheet_syntax::syntax_tree::{RelativeSelector, RuleIdentifier, Simple};

/// Whether a compound leaves every element it selects unscoped: Svelte's `is_global` or
/// `is_global_like`, or a compound after a `:global` block in its chain.
#[must_use]
pub fn is_global(source_text: &str, rel: &RelativeSelector) -> bool {
    rel.global || is_explicitly_global(source_text, rel) || is_global_like(source_text, rel)
}

/// Whether a compound may select an element outside the component: Svelte's `is_global` of its
/// pruning. `rule_reaches` tells it of the rule an `&` stands for.
pub fn reaches_outside(
    source_text: &str,
    rel: &RelativeSelector,
    rule_reaches: &impl Fn(RuleIdentifier) -> bool,
) -> bool {
    is_global(source_text, rel) || all_reach_outside(source_text, rel, &rel.simple, rule_reaches)
}

/// Whether `simple`, selectors of the compound `rel`, leave it free to select an element outside
/// the component, and at least one of them names such an element.
pub(super) fn all_reach_outside<'a>(
    source_text: &str,
    rel: &RelativeSelector,
    simple: impl IntoIterator<Item = &'a Simple>,
    rule_reaches: &impl Fn(RuleIdentifier) -> bool,
) -> bool {
    let mut names_one = false;
    simple.into_iter().all(|simple| {
        let names = match simple {
            Simple::Nesting(_) => rel.parent_rule.is_some_and(rule_reaches),
            Simple::PseudoClass {
                arguments: Some(_),
                selectors,
                ..
            } if simple.is_pseudo(source_text, &["is", "where"]) => selectors.iter().any(|s| {
                s.parts
                    .iter()
                    .all(|part| reaches_outside(source_text, part, rule_reaches))
            }),
            _ => return is_unscoped_pseudo_class(source_text, simple),
        };
        names_one |= names;
        names
    }) && names_one
}

/// Svelte's `is_global`: `:global`, or a `:global(...)` that every other selector of its compound
/// leaves unscoped, as `.x` in `:global(button).x` does not.
#[must_use]
pub fn is_explicitly_global(source_text: &str, rel: &RelativeSelector) -> bool {
    let first = rel.simple.first();
    first.is_pseudo(source_text, &["global"])
        && (matches!(
            first,
            Simple::PseudoClass {
                arguments: None,
                ..
            }
        ) || rel.simple.iter().all(|simple| {
            matches!(simple, Simple::PseudoElement { .. })
                || is_unscoped_pseudo_class(source_text, simple)
        }))
}

/// Svelte's `is_outer_global`: `:global`, or a `:global(...)` whose compound holds only
/// pseudo-classes and pseudo-elements, which may still scope what their arguments hold.
pub(super) fn is_outer_global(source_text: &str, rel: &RelativeSelector) -> bool {
    let first = rel.simple.first();
    first.is_pseudo(source_text, &["global"])
        && (matches!(
            first,
            Simple::PseudoClass {
                arguments: None,
                ..
            }
        ) || rel.simple.iter().all(|simple| {
            matches!(
                simple,
                Simple::PseudoClass { .. } | Simple::PseudoElement { .. }
            )
        }))
}

/// Svelte's `is_unscoped_pseudo_class`: a pseudo-class that does not scope its compound.
#[must_use]
pub fn is_unscoped_pseudo_class(source_text: &str, simple: &Simple) -> bool {
    let Simple::PseudoClass {
        arguments,
        selectors,
        ..
    } = simple
    else {
        return false;
    };
    let scoping = simple.is_pseudo(source_text, &["has", "is", "where"])
        || (simple.is_pseudo(source_text, &["not"])
            && arguments.is_some()
            && !selectors.iter().all(|s| s.parts.len() == 1));
    !scoping
        || arguments.is_none()
        || selectors.iter().all(|s| {
            s.parts
                .iter()
                .all(|part| is_explicitly_global(source_text, part))
        })
}

/// Svelte's `is_global_like`, without the compounds after a `:global` block.
fn is_global_like(source_text: &str, rel: &RelativeSelector) -> bool {
    let pseudo_only = rel.simple.iter().all(|simple| {
        matches!(
            simple,
            Simple::PseudoClass { .. } | Simple::PseudoElement { .. }
        )
    });
    let first = rel.simple.first();
    let unscoped_first = first.is_pseudo(source_text, &["host"])
        || matches!(first, Simple::PseudoElement { name, .. } if matches!(
            name.text(source_text),
            "view-transition"
                | "view-transition-group"
                | "view-transition-old"
                | "view-transition-new"
                | "view-transition-image-pair"
        ));
    (pseudo_only && unscoped_first)
        || (rel
            .simple
            .iter()
            .any(|s| s.is_pseudo(source_text, &["root"]))
            && !rel
                .simple
                .iter()
                .any(|s| s.is_pseudo(source_text, &["has"])))
}
