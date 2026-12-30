//! The branches of an `{#if}` block.

use super::{Component, TemplateNode, TemplateNodeIdentifier};

impl Component {
    /// `{#if a}…{:else if b}…{:else}…{/if}` as the `If` nodes `[a, b]`: an `{:else if}` is an `If`
    /// that is the only child of the previous one's `alternate`.
    #[must_use]
    pub fn if_branches(&self, identifier: TemplateNodeIdentifier) -> Vec<TemplateNodeIdentifier> {
        let mut branches = vec![identifier];
        let mut last = identifier;
        while let TemplateNode::If {
            alternate: Some(a), ..
        } = self.node(last)
        {
            match self.children(*a) {
                [only] if matches!(self.node(*only), TemplateNode::If { elseif: true, .. }) => {
                    branches.push(*only);
                    last = *only;
                }
                _ => break,
            }
        }
        branches
    }

    /// Where svelte starts the block `identifier`: an `{:else if}` starts at its brace, which its
    /// span leaves out.
    #[must_use]
    pub fn block_start(&self, identifier: TemplateNodeIdentifier, source_text: &str) -> u32 {
        let node = self.node(identifier);
        let start = node.span().start_offset;
        if !matches!(node, TemplateNode::If { elseif: true, .. }) {
            return start;
        }
        let brace = source_text[..start as usize].rfind('{');
        brace.map_or(start, |at| at as u32)
    }
}
