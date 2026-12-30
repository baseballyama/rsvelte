use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use super::{ClientCompilationContext, Frag, Lists, Memo, NodeVar};
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::slot_element::{SlotAttribute, slot_attributes, slot_call};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `SlotElement` (client): a value with a call is read from a derived, and those
    /// deriveds and the call share a block.
    pub(super) fn slot_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) -> super::R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("a slot element")
        };
        frag.tpl.push_comment();
        // Before the attributes, which may read them.
        let lets = self.let_directives(identifier, element)?;
        let mut memo = Memo::slot();
        let (mut name, mut properties, mut spreads) = (None, Vec::new(), Vec::new());
        for attribute in slot_attributes(tree.attributes(element.attributes), self.source_text) {
            match attribute {
                SlotAttribute::Spread(e) => spreads.push(b.thunk(self.expression(e))),
                SlotAttribute::Name(a) => name = Some(self.attribute_value(a, &mut memo, false).0),
                SlotAttribute::Prop(a) => {
                    let (value, has_state) = self.attribute_value(a, &mut memo, false);
                    let key = a.name.text(self.source_text);
                    properties.push(if has_state {
                        b.getter(key, value)
                    } else {
                        b.init(key, value)
                    });
                }
            }
        }
        let fallback = if tree.children(element.children).is_empty() {
            None
        } else {
            let body = self.fragment(element.children)?;
            Some(b.arrow_block(b.parameters(["$$anchor"]), body, false))
        };
        l.initializer.extend(lets);
        let mut call = slot_call(
            b,
            node.id(b),
            name,
            properties,
            spreads,
            fallback,
            Target::Client,
        );
        let start = tree.node(identifier).span.start_offset;
        if let (Some(location), Expression::CallExpression(slot)) =
            (self.location(start, true), &mut call)
        {
            slot.arguments.push(location.into());
        }
        let render = vec![b.statement(call)];
        let statements = self.memoized(memo, node, node.name(), render, 0, false);
        l.initializer.push(super::single_or_block(b, statements));
        Ok(())
    }
}
