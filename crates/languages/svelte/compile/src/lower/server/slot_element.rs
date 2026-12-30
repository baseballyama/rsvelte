use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use super::promises::{Child, Promises};
use super::template::Template;
use super::{BLOCK_CLOSE, BLOCK_OPEN, R, ServerCompilationContext};
use crate::input::Target;
use crate::lower::slot_element::{SlotAttribute, slot_attributes, slot_call};

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `SlotElement` (server): the call between a block's comments.
    pub(super) fn slot_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("a slot element")
        };
        let (mut name, mut properties, mut spreads) = (None, Vec::new(), Vec::new());
        let mut promises = Promises::default();
        for attribute in slot_attributes(tree.attributes(element.attributes), self.source_text) {
            match attribute {
                SlotAttribute::Spread(e) => spreads.push(self.promised(e, &mut promises)),
                SlotAttribute::Name(a) => {
                    name = Some(self.attribute_value(a, false, false, &mut promises));
                }
                SlotAttribute::Prop(a) => {
                    let value = self.attribute_value(a, false, false, &mut promises);
                    properties.push(b.init(a.name.text(self.source_text), value));
                }
            }
        }
        let fallback = if tree.children(element.children).is_empty() {
            None
        } else {
            let body = self.fragment(element.children)?;
            Some(b.arrow_block(b.parameters([]), body, false))
        };
        let anchor = b.id("$$renderer");
        let call = slot_call(
            b,
            anchor,
            name,
            properties,
            spreads,
            fallback,
            Target::Server,
        );
        template.text(BLOCK_OPEN);
        let call = [b.statement(call)];
        template.statements(self.after_promises(promises, Child::Block, call));
        template.text(BLOCK_CLOSE);
        Ok(())
    }
}
