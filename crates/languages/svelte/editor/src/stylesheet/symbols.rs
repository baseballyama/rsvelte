//! The symbols of a component's style sheet, as the official server's CSS part lists them: each
//! selector of a rule, each `@media`, `@keyframes`, `@font-face` and `@scope`, in document order.

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;
use rsvelte_stylesheet_syntax::StyleSheet;
use rsvelte_stylesheet_syntax::syntax_tree::{Rule, RuleKind};

use crate::symbols::{Symbol, SymbolKind};

/// The identifier of the task that writes the symbols of each component's style sheet.
pub const TASK: &str = "svelte.css-symbols/default";

/// The name the server gives a symbol with no container.
pub const CONTAINER: &str = "style";

#[derive(Debug)]
pub(crate) struct StylesheetSymbols;

impl Task for StylesheetSymbols {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        let component = match rsvelte_svelte_syntax::parsed_reading_scripts_as_typescript(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        match super::of(component, text) {
            Ok(sheet) => {
                let symbols = sheet.map_or_else(Vec::new, |sheet| symbols(sheet, text));
                out.file(
                    "symbols.json",
                    crate::symbols::json(&symbols, text, CONTAINER),
                );
            }
            Err(error) => out.diagnostics.push(error),
        }
    }
}

/// The symbols of `sheet`, each before those in it, none with children.
#[must_use]
pub fn symbols(sheet: &StyleSheet, text: &str) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    visit(&sheet.rules, sheet, text, false, &mut symbols);
    symbols
}

/// `in_style_rule` where the rules are right in a style rule's block, where the server's parser
/// reads only `@media` and `@scope` of the at-rules it names.
fn visit(
    rules: &[Rule],
    sheet: &StyleSheet,
    text: &str,
    in_style_rule: bool,
    out: &mut Vec<Symbol>,
) {
    let symbol = |name: String, kind: SymbolKind, span: Span| Symbol {
        name,
        kind,
        span,
        children: Vec::new(),
    };
    for rule in rules {
        match &rule.kind {
            RuleKind::Style { selectors, .. } => {
                for selector in selectors {
                    let span = Span::new(selector.span.start_offset, rule.span.end_offset);
                    let name = selector.span.text(text).to_owned();
                    out.push(symbol(name, SymbolKind::Class, span));
                }
            }
            RuleKind::At {
                name,
                prelude,
                keyframes,
                ..
            } => {
                let prelude = without_leading_comments(*prelude, sheet).text(text);
                let named = match name.text(text) {
                    "media" => Some((format!("@media {prelude}"), SymbolKind::Module)),
                    "scope" if prelude.is_empty() => {
                        Some(("@scope".to_owned(), SymbolKind::Module))
                    }
                    "scope" => Some((format!("@scope {prelude}"), SymbolKind::Module)),
                    _ if in_style_rule => None,
                    _ if *keyframes => Some((format!("@keyframes {prelude}"), SymbolKind::Class)),
                    "font-face" => Some(("@font-face".to_owned(), SymbolKind::Class)),
                    _ => None,
                };
                if let Some((name, kind)) = named {
                    out.push(symbol(name, kind, rule.span));
                }
            }
            RuleKind::Keyframe { .. } => {}
        }
        // An at-rule's block reads at-rules as the sheet does, even in a style rule.
        let in_style_rule = matches!(rule.kind, RuleKind::Style { .. });
        visit(&rule.children, sheet, text, in_style_rule, out);
    }
}

/// `prelude` from its first token that is not a comment, where the server's media list starts.
fn without_leading_comments(prelude: Span, sheet: &StyleSheet) -> Span {
    let mut start = prelude.start_offset;
    let first = sheet.comments.partition_point(|c| c.start_offset < start);
    for comment in &sheet.comments[first..] {
        if comment.start_offset != start || comment.end_offset > prelude.end_offset {
            break;
        }
        start = comment.end_offset;
        // The whitespace after the comment.
        if let Ok(space) = sheet
            .whitespace
            .binary_search_by_key(&start, |w| w.start_offset)
        {
            let space = sheet.whitespace[space];
            start = space.end_offset.min(prelude.end_offset);
        }
    }
    Span::new(start, prelude.end_offset)
}
