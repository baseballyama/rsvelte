//! Where the corpus asks an editor feature in a style sheet, as the oracle picks the places from
//! Svelte's tree.

use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::language_service::scanner::{Scanner, TokenType};
use rsvelte_stylesheet_syntax::syntax_tree::{Rule, RuleKind};

/// The most places asked in one sheet, so a long sheet does not swell the corpus.
const LIMIT: usize = 80;

/// At the start and the end of each selector of a rule and at each simple selector in it, at the
/// start and the end of each declaration's property, in each at-rule's name, and with `values` at
/// the start and the end of each value that only a `:` and spaces part from its property: the
/// first [`LIMIT`] in the sheet.
pub(super) fn places(sheet: &StyleSheet, text: &str, values: bool) -> Vec<u32> {
    let mut offsets = Vec::new();
    let mut places = Places {
        sheet,
        text,
        values,
        out: &mut offsets,
    };
    places.visit(&sheet.rules);
    offsets.sort_unstable();
    offsets.dedup();
    offsets.truncate(LIMIT);
    offsets
}

struct Places<'a> {
    sheet: &'a StyleSheet,
    text: &'a str,
    values: bool,
    out: &'a mut Vec<u32>,
}

impl Places<'_> {
    fn visit(&mut self, rules: &[Rule]) {
        for rule in rules {
            match &rule.kind {
                RuleKind::Style { selectors, .. } => {
                    for selector in selectors {
                        self.out.push(selector.span.start_offset);
                        self.out.push(selector.span.end_offset);
                        let simple = selector.parts.iter().flat_map(|part| part.simple.iter());
                        self.out
                            .extend(simple.map(|simple| simple.span().start_offset));
                    }
                }
                RuleKind::At { .. } => self.out.push(rule.span.start_offset + 1),
                RuleKind::Keyframe { .. } => {}
            }
            for declaration in &rule.declarations {
                self.out.push(declaration.property.start_offset);
                self.out.push(declaration.property.end_offset);
                let between = Span::new(
                    declaration.property.end_offset,
                    declaration.value.start_offset,
                );
                if self.values && self.only_colon(between) {
                    self.out.push(declaration.value.start_offset);
                    self.out.push(declaration.value.end_offset);
                }
            }
            self.visit(&rule.children);
        }
    }

    /// Whether `span` holds a `:` and spaces, and no comment.
    fn only_colon(&self, span: Span) -> bool {
        let comments = &self.sheet.comments;
        let first = comments.partition_point(|c| c.end_offset <= span.start_offset);
        let commented = comments
            .get(first)
            .is_some_and(|c| c.start_offset < span.end_offset);
        let mut scanner = Scanner::new(self.text, span);
        let (first, second) = (scanner.scan(), scanner.scan());
        !commented && first.kind == TokenType::Colon && second.kind == TokenType::Eof
    }
}
