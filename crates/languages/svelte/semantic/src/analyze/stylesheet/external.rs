use rsvelte_kernel::index::IndexVector;
use rsvelte_stylesheet_semantic::matcher::{
    is_explicitly_global, is_global, is_unscoped_pseudo_class, reaches_outside,
};
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::syntax_tree::{
    ComplexSelector, RelativeSelector, Rule, RuleIdentifier, RuleKind, Simple,
};

/// Marks the selectors that are used whatever the component holds, and tells each parent rule that
/// can select an element outside it; empty when no rule has another inside.
pub(super) fn mark_external(
    source: &str,
    sheet: &StyleSheet,
    used: &mut [bool],
) -> IndexVector<RuleIdentifier, bool> {
    let mut marks = External {
        source,
        used,
        rule_count: sheet.rule_count,
        outside: IndexVector::new(),
    };
    marks.rules(&sheet.rules, false);
    marks.outside
}

struct External<'a> {
    source: &'a str,
    used: &'a mut [bool],
    rule_count: usize,
    outside: IndexVector<RuleIdentifier, bool>,
}

impl External<'_> {
    /// `in_global`: whether a selector of the parent rule is a lone `:global(...)` compound.
    fn rules(&mut self, rules: &[Rule], in_global: bool) {
        let source = self.source;
        for rule in rules {
            let RuleKind::Style { selectors, .. } = &rule.kind else {
                self.rules(&rule.children, in_global);
                continue;
            };
            for selector in selectors {
                self.nested(&selector.parts, in_global, false);
                if self.needs_no_element(selector, in_global) {
                    self.used[selector.id as usize] = true;
                }
            }
            if rule.children.is_empty() {
                continue;
            }
            if self.outside.is_empty() {
                self.outside = IndexVector::from_element_n(false, self.rule_count);
            }
            let rule_reaches = |rule| self.outside[rule];
            let outside = selectors.iter().any(|selector| {
                (selector.parts.iter()).all(|part| reaches_outside(source, part, &rule_reaches))
            });
            let identifier = rule.identifier.expect("a style rule has an identifier");
            self.outside[identifier] = outside;
            let global = selectors
                .iter()
                .any(|s| matches!(&*s.parts, [only] if is_explicitly_global(source, only)));
            self.rules(&rule.children, global);
        }
    }

    fn needs_no_element(&self, selector: &ComplexSelector, in_global: bool) -> bool {
        let source = self.source;
        let rule_reaches = |rule| self.outside[rule];
        let Some(first) = selector.parts.first() else {
            unreachable!("a complex selector has a compound")
        };
        let parent_reaches = first.parent_rule.is_some_and(rule_reaches);
        if selector.parts.iter().all(|part| is_global(source, part)) {
            return true;
        }
        if (parent_reaches || first.parent_rule.is_none() || !first.implicit_parent)
            && (selector.parts.iter()).all(|part| reaches_outside(source, part, &rule_reaches))
        {
            return true;
        }
        let mut simple = first.simple.iter();
        if !matches!(simple.next(), Some(Simple::Nesting(_))) {
            return false;
        }
        // Svelte takes whatever follows the `&` of a `:global(...)` rule as used.
        let unscoped = simple.next().is_none_or(|next| {
            !matches!(next, Simple::PseudoClass { .. }) || is_unscoped_pseudo_class(source, next)
        });
        in_global && unscoped
            || parent_reaches && selector.parts.len() == 1 && narrows_only(source, first)
    }

    /// Marks the selectors in the arguments of pseudo-classes; those of a global compound all count
    /// as used, at any depth.
    fn nested(&mut self, parts: &[RelativeSelector], in_global: bool, inside_global: bool) {
        for part in parts {
            let inside_global = inside_global || is_global(self.source, part);
            for simple in &part.simple {
                if let Simple::PseudoClass { selectors, .. } = simple {
                    for inner in selectors {
                        if inside_global || self.needs_no_element(inner, in_global) {
                            self.used[inner.id as usize] = true;
                        }
                        self.nested(&inner.parts, in_global, inside_global);
                    }
                }
            }
        }
    }
}

/// Per selector of a rule: whether a compound of its rule, or of one around it, can select an
/// element outside the component, or the outermost holds a `:root` or a `:global(...)`.
pub(super) fn names_outside(
    source: &str,
    sheet: &StyleSheet,
    outside: &IndexVector<RuleIdentifier, bool>,
) -> Vec<bool> {
    fn walk(
        source: &str,
        rules: &[Rule],
        around: Option<bool>,
        reaches: &impl Fn(RuleIdentifier) -> bool,
        out: &mut [bool],
    ) {
        for rule in rules {
            let inside = if let RuleKind::Style { selectors, .. } = &rule.kind {
                let mut parts = selectors.iter().flat_map(|selector| &selector.parts);
                let found = around == Some(true)
                    || parts.any(|part| {
                        reaches_outside(source, part, reaches)
                            || around.is_none() && holds_root_or_global(source, part)
                    });
                for selector in selectors {
                    out[selector.id as usize] = found;
                }
                Some(found)
            } else {
                around
            };
            walk(source, &rule.children, inside, reaches, out);
        }
    }
    let mut out = vec![false; sheet.selector_count as usize];
    walk(source, &sheet.rules, None, &|rule| outside[rule], &mut out);
    out
}

fn holds_root_or_global(source: &str, compound: &RelativeSelector) -> bool {
    compound.simple.iter().any(|simple| match simple {
        Simple::PseudoClass { arguments, .. } => {
            simple.is_pseudo(source, &["root"])
                || arguments.is_some() && simple.is_pseudo(source, &["global"])
        }
        _ => false,
    })
}

/// Whether a compound adds to its `&` only what an element outside the component can meet: an
/// attribute, a state or a pseudo-element.
fn narrows_only(source: &str, compound: &RelativeSelector) -> bool {
    compound.simple.iter().all(|simple| match simple {
        Simple::Nesting(_) | Simple::Attribute { .. } | Simple::PseudoElement { .. } => true,
        Simple::PseudoClass { .. } => !simple.is_pseudo(source, &["is", "where", "has", "not"]),
        _ => false,
    })
}

/// Per selector: whether a rule nested in a `:global {…}` block holds it. Upstream's pruning never
/// enters such a block, so its selectors are used and scope no element.
pub(super) fn in_global_blocks(source: &str, rules: &[Rule], count: usize) -> Vec<bool> {
    fn walk(source: &str, rules: &[Rule], inside: bool, out: &mut [bool]) {
        for rule in rules {
            let opens = if let RuleKind::Style { selectors, .. } = &rule.kind {
                for selector in selectors {
                    out[selector.id as usize] = inside;
                }
                selectors.iter().any(|s| s.opens_global_block(source))
            } else {
                false
            };
            walk(source, &rule.children, inside || opens, out);
        }
    }
    let mut out = vec![false; count];
    walk(source, rules, false, &mut out);
    out
}
