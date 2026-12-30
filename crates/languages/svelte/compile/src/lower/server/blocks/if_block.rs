use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Branch, Children, CompilerNodeIdentifier, NodeKind,
};

use crate::lower::server::promises::Child;
use crate::lower::server::template::Template;
use crate::lower::server::{BLOCK_CLOSE, R, ServerCompilationContext};

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `IfBlock` (server).
    pub(in crate::lower::server) fn if_block(
        &mut self,
        identifier: CompilerNodeIdentifier,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let compiler_syntax_tree = self.compiler_syntax_tree;
        let NodeKind::If {
            branches,
            otherwise,
        } = compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!()
        };
        self.if_chain(compiler_syntax_tree.branches(branches), otherwise, template)
    }

    /// A block that renders one of `branches`. The first one that waits for what those before it
    /// do not starts a block of its own, in their `{:else}`.
    fn if_chain(
        &mut self,
        branches: &[Branch],
        otherwise: Option<Children>,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let (chained, rest) = branches.split_at(
            self.waits
                .chained(branches.iter().map(|branch| branch.test)),
        );
        let mut arms = Vec::with_capacity(chained.len());
        for (index, branch) in chained.iter().enumerate() {
            let body = self.fragment(branch.body)?;
            let marker = format!("<!--[{index}-->");
            let block = self.prepend_block_marker(body, &marker);
            arms.push((self.expression(branch.test), block));
        }
        let final_body = match (rest, otherwise) {
            ([], None) => Vec::new(),
            ([], Some(otherwise)) => self.fragment(otherwise)?,
            (rest, otherwise) => {
                let mut nested = Template::new(self.b);
                self.if_chain(rest, otherwise, &mut nested)?;
                nested.finish()
            }
        };
        let mut chain = self.prepend_block_marker(final_body, "<!--[-1-->");
        for (test, block) in arms.into_iter().rev() {
            chain = self.b.if_(test, block, Some(chain));
        }
        let suspension = self.suspension(chained[0].test);
        template.statements(self.suspended(&suspension, Child::Block, [chain]));
        template.text(BLOCK_CLOSE);
        Ok(())
    }
}
