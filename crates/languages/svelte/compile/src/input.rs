use rsvelte_svelte_semantic::input::ComponentInput;

#[derive(Clone, Copy, Debug)]
pub struct CompileInput<'a> {
    pub component: ComponentInput<'a>,
    pub preserve_whitespace: bool,
    pub renderer: Renderer,
    /// The `experimental.async` option: `await` suspends rendering instead of being an error.
    pub experimental_async: bool,
}

impl<'a> From<ComponentInput<'a>> for CompileInput<'a> {
    fn from(component: ComponentInput<'a>) -> Self {
        Self {
            component,
            preserve_whitespace: false,
            renderer: Renderer::Dom,
            experimental_async: false,
        }
    }
}

/// What a client component renders with: the official `customRenderer` option, of which only its
/// absence is ported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// No custom renderer: each component sets the DOM's operations up by importing a module.
    #[default]
    Dom,
}

/// The official `dev` and `hmr` options.
///
/// A development build checks at runtime what a production one trusts and records where each
/// node came from; hot module replacement lets a client component be swapped while it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Development {
    pub dev: bool,
    pub hmr: bool,
}

impl Development {
    pub const DEV: Self = Self {
        dev: true,
        hmr: false,
    };
    pub const HMR: Self = Self {
        dev: true,
        hmr: true,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Client,
    Server,
}

impl Target {
    /// The module the output imports Svelte's runtime from, as `$`.
    pub(crate) const fn runtime(self) -> &'static str {
        match self {
            Self::Client => "svelte/internal/client",
            Self::Server => "svelte/internal/server",
        }
    }

    /// The measured phase that lowers to this target.
    pub(crate) const fn lower_phase(self) -> &'static str {
        match self {
            Self::Client => "svelte.lower.client",
            Self::Server => "svelte.lower.server",
        }
    }
}

pub(crate) fn static_string<'a>(
    input: &CompileInput<'a>,
    value: &'a rsvelte_svelte_semantic::compiler_syntax_tree::AttributeValue,
) -> Option<&'a str> {
    use rsvelte_svelte_semantic::compiler_syntax_tree::AttributeValue;
    match value {
        AttributeValue::Static(value) => Some(value),
        AttributeValue::Expression { expression, .. } | AttributeValue::Shorthand(expression) => {
            match input
                .component
                .javascript
                .get_expression(*expression)
                .get_inner_expression()
            {
                oxc_ast::ast::Expression::StringLiteral(literal) => literal.value.as_str(),
                _ => None,
            }
        }
        _ => None,
    }
}
