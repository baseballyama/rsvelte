use rsvelte_lint_runner::catalog::Category;
use rsvelte_lint_runner::finding::Fix;
use rsvelte_lint_runner::rule::{Report, Reporter};
use rsvelte_svelte_syntax::syntax_tree::{Part, TemplateNode};

use super::shared::constant_string::{root, string_if_constant};
use super::shared::markup::{is_attribute, parts, quote, value_span};
use crate::rule::{File, Files, RuleDefinition, SvelteRule, without_options};

pub(super) static RULE: RuleDefinition = RuleDefinition {
    name: "svelte/no-dynamic-slot-name",
    files: Files::Components,
    category: Category::Correctness,
    configure: without_options::<NoDynamicSlotName>,
};

#[derive(Debug, Default)]
struct NoDynamicSlotName;

impl SvelteRule for NoDynamicSlotName {
    fn check(&self, file: &File<'_>, reporter: &mut Reporter<'_>) {
        let component = file.component().expect("a component rule");
        let source = file.source();
        for node in &component.nodes {
            let TemplateNode::Element {
                name, attributes, ..
            } = *node
            else {
                continue;
            };
            let element = name.text(source);
            if element != "slot" {
                continue;
            }
            for attribute in component.attributes(attributes) {
                if !is_attribute(component, source, element, attribute)
                    || attribute.name.text(source) != "name"
                {
                    continue;
                }
                let value = parts(component, attribute);
                if value.is_empty() {
                    reporter.report(Report::range(
                        "`<slot>` name requires a value.",
                        attribute.span,
                    ));
                    continue;
                }
                for part in value {
                    let Part::Expression { expression, span } = *part else {
                        continue;
                    };
                    let expression = root(
                        file.semantic(),
                        component.javascript.get_expression(expression),
                    );
                    let report = Report::range("`<slot>` name cannot be dynamic.", span);
                    let Some(text) = string_if_constant(expression) else {
                        reporter.report(report);
                        continue;
                    };
                    let fix = if value.len() == 1 {
                        is_safe(&text, Some("\"")).then(|| {
                            Fix::replace(
                                value_span(component, file.tokens(), attribute)
                                    .expect("a written value"),
                                format!("\"{text}\""),
                            )
                        })
                    } else {
                        is_safe(&text, quote(component, file.tokens(), source, attribute))
                            .then(|| Fix::replace(span, text))
                    };
                    reporter.report(match fix {
                        Some(fix) => report.fix(fix),
                        None => report,
                    });
                }
            }
        }
    }
}

/// Whether `text` reads back as itself inside a value with this quote: markup reads a brace as
/// an expression, `&` as a character reference, and the quote (or, unquoted, a space) as the
/// value's end.
fn is_safe(text: &str, quote: Option<&str>) -> bool {
    text.chars().all(|c| match quote {
        _ if matches!(c, '{' | '}' | '&') => false,
        Some(quote) => !quote.starts_with(c),
        None => !(c.is_ascii_whitespace() || matches!(c, '"' | '\'' | '=' | '<' | '>' | '`')),
    })
}
