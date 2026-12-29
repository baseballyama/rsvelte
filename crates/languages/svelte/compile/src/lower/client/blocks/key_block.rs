use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use crate::lower::builder::Runtime;
use crate::lower::client::{ClientCompilationContext, Frag, Lists, NodeVar, R};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `KeyBlock` (client): `$.key(node, () => key, ($$anchor) => { … })`.
    pub(in crate::lower::client) fn key_block(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) -> R<()> {
        let b = self.b;
        frag.tpl.push_comment();
        let NodeKind::Key { expression, body } = self.compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!("a key block")
        };
        let suspension = self.suspension(expression);
        let (key, awaited) = self.awaited(&suspension, self.expression(expression), "$$key");
        let key = b.thunk(key);
        let body = self.fragment(body)?;
        let render = self.anchor_arrow(body);
        let start = self.compiler_syntax_tree.node(identifier).span.start_offset;
        let call = b.runtime("key", [node.id(b), key, render]);
        let statement = self.svelte_meta(call, start, "key", None);
        l.initializer.push(if suspension.is_async() {
            self.suspended(node, &suspension, awaited, "$$key", vec![statement])
        } else {
            statement
        });
        Ok(())
    }
}
