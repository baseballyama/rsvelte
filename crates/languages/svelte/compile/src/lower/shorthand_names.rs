//! Upstream gives the names that a directive spells no location: the expression a `bind:value`,
//! `class:active` or `style:color` shorthand stands for, and the target of a `use:`, a transition
//! or an `animate:`.
//! So nothing that reads one maps back to the source.

use oxc_ast_visit::VisitMut;
use oxc_span::{GetSpan, SPAN, Span};
use rsvelte_svelte_semantic::compiler_syntax_tree::{AttributeValue, StyleValue};
use rsvelte_svelte_semantic::input::ComponentInput;
use rsvelte_typescript_compile::strip::SpanVisit;

/// Each output node inside a name a directive spells, unmapped.
pub(super) struct Unlocate(Vec<Span>);

impl Unlocate {
    /// The names the directives of `component` spell; `None` when it has none.
    pub(super) fn of(component: &ComponentInput<'_>) -> Option<Self> {
        let span = |e| component.javascript.get_expression(e).span();
        let mut names: Vec<Span> = (component.compiler_syntax_tree.attributes.iter())
            .filter_map(|a| match &a.value {
                &AttributeValue::Bind(e) | &AttributeValue::Class(e) => {
                    let (span, name) = (span(e), a.name.span());
                    // A shorthand's expression is its name, inside the attribute's name.
                    (name.start_offset <= span.start && span.end <= name.end_offset).then_some(span)
                }
                AttributeValue::Style { value, .. } => match **value {
                    StyleValue::Shorthand(e) => Some(span(e)),
                    _ => None,
                },
                &AttributeValue::Use { action: e, .. }
                | &AttributeValue::Transition { function: e, .. }
                | &AttributeValue::Animate { function: e, .. } => Some(span(e)),
                _ => None,
            })
            .collect();
        names.sort_unstable_by_key(|s| s.start);
        (!names.is_empty()).then_some(Self(names))
    }

    fn holds(&self, span: Span) -> bool {
        let at = self.0.partition_point(|name| name.start <= span.start);
        at > 0 && span.end <= self.0[at - 1].end
    }
}

impl SpanVisit for Unlocate {
    fn visit_span(&mut self, it: &mut Span) {
        if !it.is_empty() && self.holds(*it) {
            *it = SPAN;
        }
    }
}

impl VisitMut<'_> for Unlocate {
    fn visit_span(&mut self, it: &mut Span) {
        SpanVisit::visit_span(self, it);
    }
}
