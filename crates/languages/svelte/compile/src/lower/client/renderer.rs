//! What upstream adds where the `customRenderer` option is on: each component and each snippet
//! says which renderer it is for, so that one can render inside another's content.

use oxc_ast::ast::{Expression, LogicalOperator, Statement};
use rsvelte_svelte_semantic::renderer::Renderer;

use super::{Builder, ClientCompilationContext};
use crate::lower::builder::{Runtime, import};

/// The name each component imports its renderer by.
const RENDERER: &str = "$renderer";

/// Imports what `renderer` needs: its module, or the module that sets the DOM's operations up.
pub(super) fn push_imports<'o>(
    b: &Builder<'o>,
    renderer: &Renderer,
    imports: &mut Vec<Statement<'o>>,
) {
    imports.push(renderer.module().map_or_else(
        || import(b, None, "svelte/internal/init-operations"),
        |module| b.import_default(RENDERER, module),
    ));
    if renderer.is_enabled() {
        imports.push(import(b, None, "svelte/internal/flags/custom-renderer"));
    }
}

/// `$renderer`, or `null` for the DOM.
fn own<'o>(b: &Builder<'o>, renderer: &Renderer) -> Expression<'o> {
    if renderer.module().is_some() {
        b.id(RENDERER)
    } else {
        b.null()
    }
}

/// `$.renderer_snippet($renderer, snippet)`, where the option is on.
pub(super) fn snippet<'o>(
    b: &Builder<'o>,
    renderer: &Renderer,
    snippet: Expression<'o>,
) -> Expression<'o> {
    if renderer.is_enabled() {
        b.runtime("renderer_snippet", [own(b, renderer), snippet])
    } else {
        snippet
    }
}

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Whether a custom renderer creates the elements: they have no DOM property, delegated event
    /// or HTML template.
    pub(super) fn has_custom_renderer(&self) -> bool {
        self.renderer.module().is_some()
    }

    /// The body of a component that renders with its own renderer. In the content of another one,
    /// `$.cross` calls the component again, with `parameters`, on its own side.
    pub(super) fn with_renderer(
        &self,
        body: Vec<Statement<'o>>,
        parameters: &[&str],
    ) -> Vec<Statement<'o>> {
        if !self.renderer.is_enabled() {
            return body;
        }
        let b = self.b;
        let renderer = || own(b, self.renderer);
        let name = self.component_name.as_str();
        let component = if self.development.hmr {
            // The name holds the wrapper that made this call.
            let unwrapped =
                b.optional_member(b.computed(b.id(name), b.member(b.id("$"), "HMR")), "fn");
            b.logical(unwrapped, LogicalOperator::Coalesce, b.id(name))
        } else {
            b.id(name)
        };
        let call = b.call(
            component,
            parameters.iter().map(|parameter| b.id(parameter)),
        );
        let guest = b.arrow(b.parameters(["$$anchor"]), call);
        let cross = b.runtime("cross", [renderer(), b.id("$$anchor"), guest]);
        let pop = b.runtime("pop_renderer", [b.id("$$previous_renderer")]);
        vec![
            b.if_(
                b.runtime("is_crossing", [renderer()]),
                b.return_(Some(cross)),
                None,
            ),
            b.var(
                "$$previous_renderer",
                b.runtime("push_renderer", [renderer()]),
            ),
            b.try_finally(body, [b.statement(pop)]),
        ]
    }

    /// The last child of the element `wrapper`, which a component with CSS properties mounts at.
    pub(super) fn last_child(&self, wrapper: Expression<'o>) -> Expression<'o> {
        if self.has_custom_renderer() {
            self.b.runtime("get_last_child", [wrapper])
        } else {
            self.b.member(wrapper, "lastChild")
        }
    }

    /// A snippet to render, which must be for the custom renderer.
    pub(super) fn validated_snippet(&self, snippet: Expression<'o>) -> Expression<'o> {
        if self.has_custom_renderer() {
            self.b.runtime("validate_snippet_renderer", [snippet])
        } else {
            snippet
        }
    }
}
