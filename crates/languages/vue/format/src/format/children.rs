//! prettier's `print/children.js`.
use oxc_formatter_core::GroupId;
use rsvelte_document_printer::write::{self, Container};

use super::{Attributes, NodeIdentifier, NodeKind, Printer, R};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Between {
    None,
    Soft,
    Line,
    Hard,
}

const fn attributes_len(a: Attributes<'_>) -> usize {
    match a {
        Attributes::Template(l) => l.len(),
        Attributes::Block(l) => l.len(),
    }
}

impl Printer<'_, '_, '_> {
    pub(super) fn force_next_empty_line(&self, i: NodeIdentifier) -> bool {
        self.node(i).next.is_some_and(|x| {
            self.tree.line(self.node(i).span.end_offset) + 1
                < self.tree.line(self.node(x).span.start_offset)
        })
    }

    pub(super) fn has_leading_line_break(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.has.leading
            && n.prev.map_or_else(
                || {
                    self.tree.is_top_level(i)
                        || self.tree.line(self.node(self.tree.parent(i)).open_end)
                            < self.tree.line(n.span.start_offset)
                },
                |p| {
                    self.tree.line(self.node(p).span.end_offset)
                        < self.tree.line(n.span.start_offset)
                },
            )
    }

    pub(super) fn has_trailing_line_break(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        n.has.trailing
            && n.next.map_or_else(
                || {
                    self.tree.is_top_level(i)
                        || self
                            .node(self.tree.parent(i))
                            .close_start
                            .is_some_and(|c| self.tree.line(c) > self.tree.line(n.span.end_offset))
                },
                |x| {
                    self.tree.line(self.node(x).span.start_offset)
                        > self.tree.line(n.span.end_offset)
                },
            )
    }

    pub(super) fn surrounding_hardline(&self, i: NodeIdentifier) -> bool {
        matches!(self.tree.name(i), Some("script" | "select"))
    }

    pub(super) fn prefer_hardline_leading(&self, i: NodeIdentifier) -> bool {
        self.surrounding_hardline(i)
            || self
                .node(i)
                .prev
                .is_some_and(|p| self.prefer_hardline_trailing(p))
            || (self.has_leading_line_break(i) && self.has_trailing_line_break(i))
    }

    pub(super) fn prefer_hardline_trailing(&self, i: NodeIdentifier) -> bool {
        self.surrounding_hardline(i)
            || self.tree.name(i) == Some("br")
            || (self.has_leading_line_break(i) && self.has_trailing_line_break(i))
    }

    /// `printBetweenLine`.
    fn between(&self, prev: NodeIdentifier, next: NodeIdentifier) -> Between {
        if self.text_like(prev) && self.text_like(next) {
            let p = self.node(prev);
            if p.sensitive.trailing {
                if !p.has.trailing {
                    return Between::None;
                }
                return if self.prefer_hardline_leading(next) {
                    Between::Hard
                } else {
                    Between::Line
                };
            }
            return if self.prefer_hardline_leading(next) {
                Between::Hard
            } else {
                Between::Soft
            };
        }
        let nx = self.node(next);
        let has_attributes = matches!(
            nx.kind,
            NodeKind::Element { attributes, .. } if attributes_len(attributes) > 0
        );
        if (self.borrows_next_open_start(prev)
            && (!nx.children.is_empty() || nx.self_closing || has_attributes))
            || (self.tree.is_element(prev)
                && self.node(prev).self_closing
                && self.borrows_prev_close_end(next))
        {
            return Between::None;
        }
        let deep_borrow = self.borrows_prev_close_end(next)
            && self.last(prev).is_some_and(|l| {
                self.borrows_parent_close_start(l)
                    && self
                        .last(l)
                        .is_some_and(|ll| self.borrows_parent_close_start(ll))
            });
        if !nx.sensitive.leading || self.prefer_hardline_leading(next) || deep_borrow {
            return Between::Hard;
        }
        if nx.has.leading {
            Between::Line
        } else {
            Between::Soft
        }
    }

    fn write_between(&mut self, b: Between) {
        match b {
            Between::None => {}
            Between::Soft => write::softline(&mut self.out),
            Between::Line => write::line(&mut self.out),
            Between::Hard => write::hardline(&mut self.out),
        }
    }

    pub(super) fn force_break_children(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        self.tree.is_element(i)
            && !n.children.is_empty()
            && (matches!(
                self.tree.name(i),
                Some("html" | "head" | "ul" | "ol" | "select")
            ) || (n.display.starts_with("table") && n.display != "table-cell"))
    }

    pub(super) fn force_break_content(&self, i: NodeIdentifier) -> bool {
        let n = self.node(i);
        let has_non_text_child =
            |c: NodeIdentifier| self.node(c).children.iter().any(|&g| !self.tree.is_text(g));
        self.force_break_children(i)
            || (self.tree.is_element(i)
                && !n.children.is_empty()
                && (matches!(self.tree.name(i), Some("body" | "script" | "style"))
                    || n.children.iter().any(|&c| has_non_text_child(c))))
            || (n.children.len() == 1 && {
                let f = n.children[0];
                !self.tree.is_text(f)
                    && self.has_leading_line_break(f)
                    && (!self.node(f).sensitive.trailing || self.has_trailing_line_break(f))
            })
    }

    /// `printChildren`.
    pub(super) fn children(&mut self, i: NodeIdentifier) -> R<()> {
        let children = &self.node(i).children;
        if self.force_break_children(i) {
            write::break_parent(&mut self.out);
            for &k in children {
                if let Some(p) = self.node(k).prev {
                    let b = self.between(p, k);
                    if b != Between::None {
                        self.write_between(b);
                        if self.force_next_empty_line(p) {
                            write::hardline(&mut self.out);
                        }
                    }
                }
                self.print(k)?;
            }
            return Ok(());
        }
        let identifiers: Vec<GroupId> = children
            .iter()
            .map(|_| write::group_id(&self.out))
            .collect();
        for (index, &k) in children.iter().enumerate() {
            let prev = self.node(k).prev;
            let next = self.node(k).next;
            if self.text_like(k) {
                if let Some(p) = prev
                    && self.text_like(p)
                {
                    let b = self.between(p, k);
                    if b != Between::None {
                        if self.force_next_empty_line(p) {
                            write::hardline(&mut self.out);
                            write::hardline(&mut self.out);
                        } else {
                            self.write_between(b);
                        }
                    }
                }
                self.print(k)?;
                continue;
            }
            let prev_between = prev.map_or(Between::None, |p| self.between(p, k));
            let next_between = next.map_or(Between::None, |x| self.between(k, x));
            // The lines before the child that stay outside its group.
            let mut leading = None;
            if prev_between != Between::None {
                let p = prev.expect("a previous sibling");
                if self.force_next_empty_line(p) {
                    write::hardline(&mut self.out);
                    write::hardline(&mut self.out);
                } else if prev_between == Between::Hard {
                    write::hardline(&mut self.out);
                } else {
                    leading = Some(p);
                }
            }
            write::open(&mut self.out, Container::Group);
            if let Some(p) = leading {
                if self.text_like(p) {
                    self.write_between(prev_between);
                } else {
                    write::if_break(
                        &mut self.out,
                        identifiers[index - 1],
                        |_| {},
                        write::softline,
                    );
                }
            }
            write::open(&mut self.out, Container::NamedGroup(identifiers[index]));
            self.print(k)?;
            // The lines after it: inside its group, or, before text, after the group.
            let mut after = 0;
            if next_between != Between::None {
                let x = next.expect("a next sibling");
                if self.force_next_empty_line(k) {
                    if self.text_like(x) {
                        after = 2;
                    }
                } else if next_between == Between::Hard {
                    if self.text_like(x) {
                        after = 1;
                    }
                } else {
                    self.write_between(next_between);
                }
            }
            write::close(&mut self.out, Container::NamedGroup(identifiers[index]));
            write::close(&mut self.out, Container::Group);
            for _ in 0..after {
                write::hardline(&mut self.out);
            }
        }
        Ok(())
    }
}
