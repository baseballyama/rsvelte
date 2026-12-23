//! prettier's `printer-html.js` and `print/element.js`.
use oxc_formatter_core::FormatElement;
use rsvelte_document_printer::write::{self, Container};

use super::{Embed, NodeIdentifier, NodeKind, Printer, R};

impl<'x> Printer<'_, '_, 'x> {
    pub(super) fn print(&mut self, i: NodeIdentifier) -> R<()> {
        match &self.node(i).kind {
            NodeKind::Element { .. } => self.element(i),
            NodeKind::Text(_) => self.text(i),
            &NodeKind::Interpolation(span) => {
                let expression = self.interpolation(span)?;
                self.opening_tag_start(i);
                write::open(&mut self.out, Container::Indent);
                write::line(&mut self.out);
                self.out.write_element(expression);
                write::close(&mut self.out, Container::Indent);
                if self
                    .node(i)
                    .next
                    .is_some_and(|x| self.borrows_prev_close_end(x))
                {
                    write::lit(&mut self.out, " ");
                } else {
                    write::line(&mut self.out);
                }
                self.closing_tag_end(i);
                Ok(())
            }
            NodeKind::Root => unreachable!("the root is printed by `format`"),
        }
    }

    pub(super) fn text(&mut self, i: NodeIdentifier) -> R<()> {
        let parent = self.tree.parent(i);
        if let NodeKind::Element { embed, .. } = self.node(parent).kind
            && embed != Embed::None
        {
            let body = self.embedded(embed)?;
            write::break_parent(&mut self.out);
            self.opening_tag_prefix(i);
            self.out.write_element(body);
            self.closing_tag_suffix(i);
            return Ok(());
        }
        let NodeKind::Text(value) = &self.node(i).kind else {
            unreachable!("a text node")
        };
        let last = value.split_ascii_whitespace().count() - 1;
        write::open(&mut self.out, Container::Fill);
        for (j, w) in value.split_ascii_whitespace().enumerate() {
            if j > 0 {
                write::open(&mut self.out, Container::Entry);
                write::line(&mut self.out);
                write::close(&mut self.out, Container::Entry);
            }
            write::open(&mut self.out, Container::Entry);
            if j == 0 {
                self.opening_tag_prefix(i);
            }
            write::text(&mut self.out, w);
            if j == last {
                self.closing_tag_suffix(i);
            }
            write::close(&mut self.out, Container::Entry);
        }
        write::close(&mut self.out, Container::Fill);
        Ok(())
    }

    /// A script or style body, as `textToDoc` returns it (no trailing line).
    pub(super) fn embedded(&mut self, embed: Embed) -> R<FormatElement<'x>> {
        match embed {
            Embed::Script(content) => self.script(content),
            Embed::Style(index) => self.style(self.component.styles[index].content),
            Embed::None => unreachable!("an embedding block"),
        }
    }

    /// `printElement`.
    pub(super) fn element(&mut self, i: NodeIdentifier) -> R<()> {
        let n = self.node(i);
        let children = &n.children;
        let should_hug = children.len() == 1 && {
            let f = self.node(children[0]);
            matches!(f.kind, NodeKind::Interpolation(_))
                && f.sensitive.leading
                && !f.has.leading
                && f.sensitive.trailing
                && !f.has.trailing
        };
        let opening = write::group_id(&self.out);
        write::open(&mut self.out, Container::Group);
        write::open(&mut self.out, Container::NamedGroup(opening));
        self.opening_tag(i)?;
        write::close(&mut self.out, Container::NamedGroup(opening));
        if children.is_empty() {
            if n.has.dangling && n.sensitive.dangling {
                write::line(&mut self.out);
            }
            self.closing_tag(i);
            write::close(&mut self.out, Container::Group);
            return Ok(());
        }
        let first = children[0];
        let last = *children.last().expect("non-empty");
        if self.force_break_content(i) {
            write::break_parent(&mut self.out);
        }
        let body = if should_hug {
            Some(Container::IndentIfBreak(opening))
        } else if self.tree.is_script_like(i) && self.tree.is_top_level(i) {
            None
        } else {
            Some(Container::Indent)
        };
        if let Some(body) = body {
            write::open(&mut self.out, body);
        }
        if should_hug {
            write::if_break(&mut self.out, opening, write::softline, |_| {});
        } else if self.node(first).has.leading && self.node(first).sensitive.leading {
            write::line(&mut self.out);
        } else {
            write::softline(&mut self.out);
        }
        self.children(i)?;
        if let Some(body) = body {
            write::close(&mut self.out, body);
        }
        if self.close_end_borrowed(i) {
            if self.node(last).has.trailing && self.node(last).sensitive.trailing {
                write::lit(&mut self.out, " ");
            }
        } else if should_hug {
            write::if_break(&mut self.out, opening, write::softline, |_| {});
        } else if self.node(last).has.trailing && self.node(last).sensitive.trailing {
            write::line(&mut self.out);
        } else {
            write::softline(&mut self.out);
        }
        self.closing_tag(i);
        write::close(&mut self.out, Container::Group);
        Ok(())
    }
}
