//! What `<svelte:options>` asks of the output; the parser has rejected options upstream rejects.

use oxc_ast::ast::Expression;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::compiler_syntax_tree::{Attribute, AttributeValue};

use super::SvelteOptions;
use crate::input::CompileInput;
use crate::lower::{invalid, unsupported};

pub(super) fn read(
    input: &CompileInput<'_>,
    attributes: &[Attribute],
) -> Result<SvelteOptions, Diagnostic> {
    let source = input.component.source_text;
    // The official compiler supports a custom renderer only behind an experimental option.
    if let Some(attribute) = (attributes.iter()).find(|a| a.name.text(source) == "customRenderer") {
        return invalid(
            "svelte_options_customrenderer_disabled",
            "`customRenderer` cannot be set in `<svelte:options>` unless the \
             `experimental.customRenderer` compiler option is enabled",
            attribute.span,
        );
    }
    let mut options = SvelteOptions::default();
    for attribute in attributes {
        match attribute.name.text(source) {
            // Only runes mode is supported.
            "runes" if is_false(input, &attribute.value) => {
                return unsupported("this compiler option", attribute.span);
            }
            "customElement" => {
                options.custom_element = crate::lower::custom_element::read(input, attribute);
            }
            "css" => options.stylesheet_injected = true,
            _ => {}
        }
    }
    Ok(options)
}

fn is_false(input: &CompileInput<'_>, value: &AttributeValue) -> bool {
    let (AttributeValue::Expression { expression, .. } | AttributeValue::Shorthand(expression)) =
        value
    else {
        return false;
    };
    matches!(
        input
            .component
            .javascript
            .get_expression(*expression)
            .without_parentheses(),
        Expression::BooleanLiteral(literal) if !literal.value
    )
}
