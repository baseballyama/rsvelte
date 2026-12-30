//! What a component renders with: Svelte's experimental `customRenderer` option.

use oxc_ast::ast::Expression;
use rsvelte_kernel::computation::database::{Artifact, DocumentContext, Facet};
use rsvelte_svelte_syntax::Parsed;
use rsvelte_svelte_syntax::syntax_tree::{AttributeValue, Component, Part, decode_attribute};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// The option is off: every component renders to the DOM.
    #[default]
    Dom,
    /// The option is on. The component renders with this module's `$renderer`, or to the DOM
    /// without one, beside components that do not.
    Enabled(Option<String>),
}

/// The renderer of a component compiled without the option.
pub static DOM: Renderer = Renderer::Dom;

impl Renderer {
    /// The option's renderer `module`.
    ///
    /// # Errors
    ///
    /// The module is a relative path; the error is svelte's.
    pub fn named(module: String) -> Result<Self, String> {
        let relative = module.strip_prefix('.').is_some_and(|rest| {
            let rest = rest.strip_prefix('.').unwrap_or(rest);
            rest.is_empty() || rest.starts_with(['/', '\\'])
        });
        if relative {
            return Err(format!(
                "experimental.customRenderer cannot be a relative path, because it would be \
                 resolved relative to each component. Use a package name, an alias or an absolute \
                 path instead (received \"{module}\")"
            ));
        }
        Ok(Self::Enabled(Some(module)))
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        matches!(self, Self::Enabled(_))
    }

    /// The module of the custom renderer. Upstream renders to the DOM for an empty name.
    #[must_use]
    pub fn module(&self) -> Option<&str> {
        match self {
            Self::Enabled(Some(module)) if !module.is_empty() => Some(module),
            _ => None,
        }
    }

    /// Whether a module is named, be it by an empty name, which upstream's checks of the style
    /// sheet's options ask.
    #[must_use]
    pub const fn is_named(&self) -> bool {
        matches!(self, Self::Enabled(Some(_)))
    }

    /// This option for `component`, whose `<svelte:options customRenderer>` wins over it.
    #[must_use]
    pub fn of(&self, component: &Component, source: &str) -> Self {
        if !self.is_enabled() {
            return Self::Dom;
        }
        let Some(attribute) = component.svelte_option(source, "customRenderer") else {
            return self.clone();
        };
        let AttributeValue::Parts(parts) = attribute.value else {
            return self.clone();
        };
        // To upstream an empty name turns the option off for what a component sets.
        if self.is_named() && self.module().is_none() {
            return Self::Dom;
        }
        // The parser takes one text, or one string or `null`.
        Self::Enabled(match component.parts(parts) {
            [Part::Text(text)] => Some(decode_attribute(text.text(source)).into_owned()),
            [Part::Expression { expression, .. }] => {
                match component
                    .javascript
                    .get_expression(*expression)
                    .without_parentheses()
                {
                    Expression::StringLiteral(module) => {
                        Some(module.value.as_str().unwrap_or_default().to_owned())
                    }
                    _ => None,
                }
            }
            _ => None,
        })
    }
}

/// The `experimental.customRenderer` option.
#[derive(Debug)]
pub struct RendererOption;

impl Facet for RendererOption {
    type Output = Renderer;

    const NAME: &'static str = "svelte.renderer_option";
}

/// What the document's component renders with.
#[derive(Debug)]
pub struct Rendered;

impl Artifact for Rendered {
    type Output = Renderer;

    const NAME: &'static str = "svelte.renderer";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        match (context.facet::<RendererOption>(), context.get::<Parsed>()) {
            (Some(option), Ok(component)) => option.of(component, context.source_text()),
            _ => Renderer::Dom,
        }
    }
}
