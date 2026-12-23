//! prettier's `print/tag.js`, and the node queries it reads.
use rsvelte_document_printer::write;

use super::{Node, NodeIdentifier, NodeKind, Printer, R};

impl<'a> Printer<'a, '_, '_> {
    pub(super) fn node(&self, i: NodeIdentifier) -> &'a Node<'a> {
        &self.tree.nodes[i]
    }

    pub(super) fn first(&self, i: NodeIdentifier) -> Option<NodeIdentifier> {
        self.node(i).children.first().copied()
    }

    pub(super) fn last(&self, i: NodeIdentifier) -> Option<NodeIdentifier> {
        self.node(i).children.last().copied()
    }

    /// `isTextLikeNode` (there are no comments).
    pub(super) fn text_like(&self, i: NodeIdentifier) -> bool {
        self.tree.is_text(i)
    }

    /// `isTextLikeNode(getLastDescendant(node))`; an interpolation's last descendant is its text.
    pub(super) fn last_descendant_text_like(&self, i: NodeIdentifier) -> bool {
        match self.node(i).kind {
            NodeKind::Text(_) | NodeKind::Interpolation(_) => true,
            _ => self
                .last(i)
                .is_some_and(|l| self.last_descendant_text_like(l)),
        }
    }

    pub(super) fn borrows_prev_close_end(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.prev.is_some_and(|p| !self.text_like(p)) && n.sensitive.leading && !n.has.leading
    }

    pub(super) fn borrows_last_child_close_end(&self, i: NodeIdentifier) -> bool {
        self.last(i).is_some_and(|l| {
            let l2 = self.node(l);
            l2.sensitive.trailing && !l2.has.trailing && !self.last_descendant_text_like(l)
        })
    }

    pub(super) fn borrows_parent_close_start(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.next.is_none()
            && !n.has.trailing
            && n.sensitive.trailing
            && self.last_descendant_text_like(i)
    }

    pub(super) fn borrows_next_open_start(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.next.is_some_and(|x| !self.text_like(x))
            && self.text_like(i)
            && n.sensitive.trailing
            && !n.has.trailing
    }

    pub(super) fn borrows_parent_open_end(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.prev.is_none() && n.sensitive.leading && !n.has.leading
    }

    pub(super) fn open_start_marker(&mut self, i: NodeIdentifier) {
        match self.node(i).kind {
            NodeKind::Interpolation(_) => write::lit(&mut self.out, "{{"),
            NodeKind::Element { name, .. } => write::text_parts(&mut self.out, ["<", name]),
            _ => unreachable!("only tags have markers"),
        }
    }

    pub(super) fn close_start_marker(&mut self, i: NodeIdentifier) {
        let name = self.tree.name(i).expect("an element");
        write::text_parts(&mut self.out, ["</", name]);
    }

    pub(super) fn close_end_marker(&mut self, i: NodeIdentifier) {
        let marker = match self.node(i).kind {
            NodeKind::Interpolation(_) => "}}",
            NodeKind::Element { .. } if self.node(i).self_closing => "/>",
            _ => ">",
        };
        write::lit(&mut self.out, marker);
    }

    pub(super) fn closing_tag(&mut self, i: NodeIdentifier) {
        if !self.node(i).self_closing {
            self.closing_tag_start(i);
        }
        self.closing_tag_end(i);
    }

    pub(super) fn closing_tag_start(&mut self, i: NodeIdentifier) {
        if self
            .last(i)
            .is_some_and(|l| self.borrows_parent_close_start(l))
        {
            return;
        }
        if self.borrows_last_child_close_end(i) {
            let l = self.last(i).expect("a last child");
            self.close_end_marker(l);
        }
        self.close_start_marker(i);
    }

    /// Whether the next sibling (or, for a last child, the parent) prints this node's
    /// closing-tag end marker.
    pub(super) fn close_end_borrowed(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.next.map_or_else(
            || self.borrows_last_child_close_end(self.tree.parent(i)),
            |x| self.borrows_prev_close_end(x),
        )
    }

    pub(super) fn closing_tag_end(&mut self, i: NodeIdentifier) {
        if self.close_end_borrowed(i) {
            return;
        }
        self.close_end_marker(i);
        self.closing_tag_suffix(i);
    }

    pub(super) fn closing_tag_suffix(&mut self, i: NodeIdentifier) {
        if self.borrows_parent_close_start(i) {
            let p = self.tree.parent(i);
            self.close_start_marker(p);
        } else if self.borrows_next_open_start(i) {
            let x = self.node(i).next.expect("a next sibling");
            self.open_start_marker(x);
        }
    }

    pub(super) fn opening_tag_prefix(&mut self, i: NodeIdentifier) {
        if self.borrows_parent_open_end(i) {
            write::lit(&mut self.out, ">");
        } else if self.borrows_prev_close_end(i) {
            let p = self.node(i).prev.expect("a previous sibling");
            self.close_end_marker(p);
        }
    }

    pub(super) fn opening_tag_start(&mut self, i: NodeIdentifier) {
        if self
            .node(i)
            .prev
            .is_some_and(|p| self.borrows_next_open_start(p))
        {
            return;
        }
        self.opening_tag_prefix(i);
        self.open_start_marker(i);
    }

    pub(super) fn opening_tag(&mut self, i: NodeIdentifier) -> R<()> {
        self.opening_tag_start(i);
        self.attributes(i)?;
        if !(self.node(i).self_closing
            || self
                .first(i)
                .is_some_and(|f| self.borrows_parent_open_end(f)))
        {
            write::lit(&mut self.out, ">");
        }
        Ok(())
    }
}
