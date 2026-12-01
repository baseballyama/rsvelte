//! Where the corpus asks for a hover in a style sheet, as the oracle picks the places from Svelte's
//! tree.

use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::syntax_tree::{Rule, RuleKind};

/// The most places asked in one sheet, so a long sheet does not swell the corpus.
const LIMIT: usize = 80;

/// At the start and the end of each selector of a rule and at each simple selector in it, at the
/// start and the end of each declaration's property, and in each at-rule's name: the first
/// [`LIMIT`] in the sheet.
pub(super) fn places(sheet: &StyleSheet) -> Vec<u32> {
    let mut offsets = Vec::new();
    visit(&sheet.rules, &mut offsets);
    offsets.sort_unstable();
    offsets.dedup();
    offsets.truncate(LIMIT);
    offsets
}

fn visit(rules: &[Rule], out: &mut Vec<u32>) {
    for rule in rules {
        match &rule.kind {
            RuleKind::Style { selectors, .. } => {
                for selector in selectors {
                    out.push(selector.span.start_offset);
                    out.push(selector.span.end_offset);
                    let simple = selector.parts.iter().flat_map(|part| part.simple.iter());
                    out.extend(simple.map(|simple| simple.span().start_offset));
                }
            }
            RuleKind::At { .. } => out.push(rule.span.start_offset + 1),
            RuleKind::Keyframe { .. } => {}
        }
        for declaration in &rule.declarations {
            out.push(declaration.property.start_offset);
            out.push(declaration.property.end_offset);
        }
        visit(&rule.children, out);
    }
}
