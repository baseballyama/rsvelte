use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, Element};

use crate::lower::attributes::synthetic_value;
use crate::lower::server::special::Hoisted;
use crate::lower::server::template::Template;
use crate::lower::server::{R, ServerCompilationContext};

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `RegularElement`'s `is_select_special` / `is_option_special` branches: the
    /// renderer writes the element, so it can mark the selected option.
    pub(super) fn select_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        el: &Element,
        tag: &str,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let b = self.b;
        let compiler_syntax_tree = self.compiler_syntax_tree;
        let synthetic = synthetic_value(
            compiler_syntax_tree,
            self.javascript,
            self.res,
            self.source_text,
            tag,
            el,
        );
        let body = if let Some(e) = synthetic {
            self.expression(e)
        } else {
            let region = self.plan.fragment(el.children);
            let mut inner = Template::new(b);
            self.hoisted_elements(&region.hoisted, (Hoisted::All, |_| false), &mut inner)?;
            self.process_children(&region.items, &mut inner)?;
            let mut statements = inner.finish();
            // Upstream records an option the renderer writes, not a select.
            if tag == "option" {
                let start = compiler_syntax_tree.node(identifier).span.start_offset;
                statements.splice(0..0, self.push_element(b.string(tag), start));
                statements.extend(self.pop_element());
            }
            b.arrow_block(b.parameters(["$$renderer"]), statements, false)
        };
        let (mut arguments, _) = self.spread_args(
            identifier,
            tag,
            compiler_syntax_tree.attributes(el.attributes),
            true,
        );
        arguments.insert(1, Some(body));
        if compiler_syntax_tree.is_customizable_select(el, self.source_text) {
            // Upstream passes `true` after the attributes, the scoping class, classes, styles
            // and flags.
            arguments.resize_with(6, || None);
            arguments.push(Some(b.boolean(true)));
        }
        let call = b.call_some(b.member(b.id("$$renderer"), tag), arguments);
        template.statement(b.statement(call));
        Ok(())
    }
}
