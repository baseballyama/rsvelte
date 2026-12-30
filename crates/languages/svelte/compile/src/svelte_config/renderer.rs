//! `compilerOptions.experimental.customRenderer`, which decides how a component's elements are
//! checked.

use oxc_ast::ast::{ObjectExpression, ObjectPropertyKind};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_svelte_semantic::renderer::{Renderer, RendererOption};

use super::{Evaluator, Static, near};

/// Answers [`RendererOption`] for a file whose compile no host configures from the configuration
/// above it, as the tools that only check a component do.
pub fn register_renderer(registry: &mut Registry) {
    registry.provide_fallback::<RendererOption>(
        "svelte.svelte_config",
        |document| document.file.is_some() && rsvelte_svelte_syntax::matches(document),
        |context| {
            let config = (context.document.file.as_deref())
                .and_then(|file| near(context.files(), file)?.ok());
            // An invalid option fails the compile before any component is read.
            (config.and_then(|config| config.renderer?.ok())).unwrap_or_default()
        },
    );
}

impl<'a> Evaluator<'a> {
    /// The `customRenderer` option, or why `compile` rejects it.
    pub(super) fn renderer(
        &self,
        experimental: &'a ObjectExpression<'a>,
    ) -> Option<Result<Renderer, String>> {
        let value = self
            .property(experimental, "customRenderer", 0)
            .and_then(|value| self.to_static(&value, 0));
        Some(match value {
            Some(Static::Undefined) => return None,
            None => {
                let sets = |property: &'a ObjectPropertyKind<'a>| {
                    let key = match property {
                        ObjectPropertyKind::ObjectProperty(property) => &property.key,
                        ObjectPropertyKind::MethodProperty(method) => &method.key,
                        ObjectPropertyKind::SpreadProperty(_) => return false,
                    };
                    self.key(key, 0).as_deref() == Some("customRenderer")
                };
                // Else a key or a spread it cannot evaluate may set it.
                if !experimental.properties.iter().any(sets) {
                    return None;
                }
                Ok(Renderer::Enabled(None))
            }
            Some(Static::Boolean(true)) => Ok(Renderer::Enabled(None)),
            Some(Static::String(module)) => Renderer::named(module),
            Some(_) => Err(
                "experimental.customRenderer should be true, a string or a function, if specified"
                    .to_owned(),
            ),
        })
    }
}
