use oxc_ast::ast::{Expression, Statement};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Branch, Children, CompilerNodeIdentifier, NodeKind,
};

use crate::lower::builder::Runtime;
use crate::lower::client::{ClientCompilationContext, Frag, Lists, NodeVar, R};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `IfBlock` (client), with `{:else if}` chains flattened.
    pub(in crate::lower::client) fn if_block(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) -> R<()> {
        frag.tpl.push_comment();
        let tree = self.compiler_syntax_tree;
        let NodeKind::If {
            branches,
            otherwise,
        } = tree.node(identifier).kind
        else {
            unreachable!()
        };
        let block = self.if_chain(tree.branches(branches), otherwise, false, node)?;
        l.initializer.push(block);
        Ok(())
    }

    /// The block at `node` that renders one of `branches`; a `nested` one is the `{:else}` of
    /// the block before it, which has not waited for what this one's test does.
    fn if_chain(
        &mut self,
        branches: &[Branch],
        otherwise: Option<Children>,
        nested: bool,
        node: &NodeVar,
    ) -> R<Statement<'o>> {
        let b = self.b;
        let (chained, rest) = branches.split_at(
            self.waits
                .chained(branches.iter().map(|branch| branch.test)),
        );
        let first = &chained[0];
        let suspension = self.suspension(first.test);
        let mut statements = Vec::new();
        let mut tests_and_renders: Vec<(Expression<'o>, Statement<'o>)> = Vec::new();
        let mut awaited = None;
        for (index, branch) in chained.iter().enumerate() {
            let test = branch.test;
            let body = self.fragment(branch.body)?;
            let cid = self.names.generate("consequent");
            statements.push(b.var(&cid, self.anchor_arrow(body)));
            let mut t = self.expression(test);
            if index == 0 && suspension.awaits {
                (t, awaited) = self.awaited(&suspension, t, "$$condition");
            } else if self.an.meta(test).has_call {
                let d = self.names.generate("d");
                let derived = b.runtime("derived", [b.arrow(b.parameters([]), t)]);
                statements.push(b.var(&d, derived));
                t = b.runtime("get", [b.id(&d)]);
            }
            let mut arguments = vec![b.id(&cid)];
            #[expect(clippy::cast_precision_loss, reason = "a branch index is small")]
            arguments.extend((index != 0).then(|| b.number(index as f64)));
            tests_and_renders.push((t, b.statement(b.call(b.id("$$render"), arguments))));
        }
        let alternate = match (rest, otherwise) {
            ([], None) => None,
            ([], Some(otherwise)) => Some(self.fragment(otherwise)?),
            (rest, otherwise) => {
                let fragment = self.names.generate("fragment");
                let node = NodeVar::bare(self.names.generate("node"));
                let block = self.if_chain(rest, otherwise, true, &node)?;
                Some(vec![
                    b.var(&fragment, b.runtime("comment", [])),
                    node.declare(b, b.runtime("first_child", [b.id(&fragment)])),
                    block,
                    b.statement(b.runtime("append", [b.id("$$anchor"), b.id(&fragment)])),
                ])
            }
        };
        let mut chain = alternate.map(|body| {
            let aid = self.names.generate("alternate");
            statements.push(b.var(&aid, self.anchor_arrow(body)));
            b.statement(b.call(b.id("$$render"), [b.id(&aid), b.number(-1.0)]))
        });
        for (t, r) in tests_and_renders.into_iter().rev() {
            chain = Some(b.if_(t, r, chain));
        }
        let f = b.arrow_block(b.parameters(["$$render"]), chain, false);
        let mut arguments = vec![node.id(b), f];
        // The runtime lets the transitions of an `{:else if}` run with the outer block's.
        arguments.extend(nested.then(|| b.boolean(true)));
        statements.push(self.svelte_meta(b.runtime("if", arguments), first.start, "if", None));
        Ok(if suspension.is_async() {
            self.suspended(node, &suspension, awaited, "$$condition", statements)
        } else {
            b.block(statements)
        })
    }
}
