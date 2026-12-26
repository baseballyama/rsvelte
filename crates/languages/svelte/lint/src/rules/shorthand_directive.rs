use rsvelte_kernel::source::tokens::Tokens;
use rsvelte_lint_runner::catalog::Category;
use rsvelte_lint_runner::finding::Fix;
use rsvelte_lint_runner::rule::{Report, Reporter};
use rsvelte_svelte_syntax::syntax_tree::{Attribute, AttributeKind, Component, Part, TokenType};

use super::shared::markup::{parts, value_span};
use super::shared::nodes;
use super::shorthand_attribute::Options;
use crate::rule::{File, Files, RuleDefinition, RuleOptions, SvelteRule};

pub(super) static RULE: RuleDefinition = RuleDefinition {
    name: "svelte/shorthand-directive",
    files: Files::Components,
    category: Category::Style,
    configure,
};

fn configure(options: &RuleOptions<'_>) -> Result<Box<dyn SvelteRule>, String> {
    let options: Options = options.single()?;
    Ok(Box::new(ShorthandDirective {
        always: options.always(),
    }))
}

#[derive(Debug)]
struct ShorthandDirective {
    always: bool,
}

impl SvelteRule for ShorthandDirective {
    fn check(&self, file: &File<'_>, reporter: &mut Reporter<'_>) {
        let component = file.component().expect("a component rule");
        let source = file.source();
        for attribute in &component.attributes {
            if !matches!(
                attribute.kind,
                AttributeKind::Bind | AttributeKind::Class | AttributeKind::Style
            ) {
                continue;
            }
            let directive = attribute
                .directive_name(&component.modifiers)
                .expect("a directive has a name");
            let name = directive.text(source);
            if attribute.shorthand {
                if !self.always {
                    reporter.report(
                        Report::range("Expected regular directive syntax.", attribute.span)
                            // After the modifiers too: `style:color|important={color}`.
                            .fix(Fix::insert(
                                attribute.name.end_offset,
                                format!("={{{name}}}"),
                            )),
                    );
                }
                continue;
            }
            if !self.always || !names_itself(component, attribute, name) {
                continue;
            }
            reporter.report(
                Report::range("Expected shorthand directive.", attribute.span).fix(remove_value(
                    component,
                    file.tokens(),
                    attribute,
                )),
            );
        }
    }
}

/// The value is `{name}`, the directive's own name.
fn names_itself(component: &Component, attribute: &Attribute, name: &str) -> bool {
    matches!(
        *parts(component, attribute),
        [Part::Expression { expression, .. }]
            if nodes::is_named(component.javascript.get_expression(expression), name)
    )
}

/// `= value`, quotes included; the whitespace around `=` stays.
fn remove_value(component: &Component, tokens: &Tokens<TokenType>, attribute: &Attribute) -> Fix {
    let value = value_span(component, tokens, attribute).expect("a written value");
    let equals = tokens.get(
        tokens
            .before(value.start_offset)
            .expect("`=` before the value"),
    );
    let mut fix = Fix::new();
    if equals.kind == TokenType::Eq {
        fix.push(equals.span, "");
        fix.push(value, "");
    }
    fix
}
