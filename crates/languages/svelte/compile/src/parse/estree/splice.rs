//! What a JavaScript part gets once all of it is written: the comments svelte attaches to its
//! nodes, which depend on the nodes after them, and the `TSParenthesizedType` around each type
//! in parentheses.

use super::Writer;
use crate::parse::comments::Attached;
use crate::parse::shape::TYPE_PARENTHESES;
use crate::parse::transfer::Mark;

/// Where a node of the part is written.
#[derive(Clone, Copy)]
pub(in crate::parse) struct Placed {
    /// Its object's token, or [`GONE`].
    at: usize,
    /// Where its values end, before those svelte gives it after the tree.
    close: usize,
    /// Where its tokens end.
    end: usize,
    /// The shape of its keys.
    shape: u32,
    /// When it was opened and closed, which orders what is put at one place.
    opened: u32,
    closed: u32,
}

/// Values taken out where oxc writes them, to write where acorn does.
pub(in crate::parse) struct Hoisted {
    tokens: Vec<u32>,
    /// Where they were written.
    from: usize,
    /// The nodes among them, by their order in the part.
    nodes: std::ops::Range<u32>,
}

/// The place of a node whose tokens were taken back.
const GONE: usize = usize::MAX;

impl Writer<'_> {
    /// The next node, whose object's token is at `at`, is open.
    pub(super) fn opened(&mut self, at: usize) {
        let opened = self.tick();
        self.placed.push(Placed {
            at,
            close: 0,
            end: 0,
            shape: 0,
            opened,
            closed: 0,
        });
    }

    /// The node opened `index`-th has all its values.
    pub(super) fn closed(&mut self, index: u32) {
        let (close, shape, closed) = (self.out.len(), self.out.open_shape(), self.tick());
        let placed = &mut self.placed[index as usize];
        (placed.close, placed.shape, placed.closed) = (close, shape, closed);
    }

    /// The node opened `index`-th is written.
    pub(super) fn ended(&mut self, index: u32) {
        self.placed[index as usize].end = self.out.len();
    }

    const fn tick(&mut self) -> u32 {
        self.clock += 1;
        self.clock
    }

    /// The nodes of the part from the `first`-th on.
    fn placed_since(&mut self, first: u32) -> &mut [Placed] {
        self.placed.get_mut(first as usize..).unwrap_or_default()
    }

    /// Keeps of the object written since `mark` only the value of its `key`, which takes back
    /// its nodes, from the `first`-th on.
    pub(super) fn keep_field(&mut self, mark: Mark, first: u32, key: &str) {
        for placed in self.placed_since(first) {
            placed.at = GONE;
        }
        if let Some(shape) = &mut self.shape {
            shape.leave_out(first);
        }
        self.out.keep_field(mark, key);
    }

    /// Takes out the one value written since `mark`, whose first node is the `first`-th.
    pub(super) fn hoisted_since(&mut self, mark: Mark, first: u32) -> Hoisted {
        Hoisted {
            tokens: self.out.cut(mark.at()),
            from: mark.at(),
            nodes: first..self.seen,
        }
    }

    /// Writes `hoisted` here, in the node opened `parent`-th.
    pub(super) fn paste(&mut self, hoisted: &Hoisted, parent: Option<u32>) {
        let to = self.out.len();
        if self.shape.is_some() {
            for placed in &mut self.placed[hoisted.nodes.start as usize..hoisted.nodes.end as usize]
            {
                for place in [&mut placed.at, &mut placed.close, &mut placed.end] {
                    if *place != GONE {
                        *place = *place - hoisted.from + to;
                    }
                }
            }
        }
        if let Some(shape) = &mut self.shape
            && let Some(node) = shape.nodes.get_mut(hoisted.nodes.start as usize)
        {
            node.parent = parent;
        }
        self.out.paste(&hoisted.tokens);
    }

    /// Puts the one value written since `mark`, whose first node is the `first`-th, in an array, a
    /// token before it.
    pub(super) fn wrap_since(&mut self, mark: Mark, first: u32) {
        for placed in self.placed_since(first) {
            for place in [&mut placed.at, &mut placed.close, &mut placed.end] {
                if *place != GONE {
                    *place += 1;
                }
            }
        }
        self.out.wrap_since(mark);
    }

    fn attached_comments(&mut self, key: &'static str, list: &[usize]) {
        if list.is_empty() {
            return;
        }
        self.key(key).array();
        for &comment in list {
            self.attached_comment(comment);
        }
        self.end();
    }

    /// Gives the nodes of the part written from the token `start` on the comments `attached`
    /// to them, the `parentheses` around them, and the first, a program, the HTML comments
    /// `program_comments`.
    pub(super) fn splice(
        &mut self,
        start: usize,
        attached: Option<&Attached>,
        parentheses: &[(u32, Vec<[u32; 2]>)],
        program_comments: &[(rsvelte_kernel::source::positions::Span, &str)],
    ) {
        let mut insertions = Vec::new();
        let none = Vec::new();
        for (index, placed) in self.placed.clone().into_iter().enumerate() {
            let lists = [
                (
                    "leadingComments",
                    attached.map_or(&none, |attached| &attached.leading[index]),
                ),
                (
                    "trailingComments",
                    attached.map_or(&none, |attached| &attached.trailing[index]),
                ),
            ];
            let comments = if index == 0 { program_comments } else { &[] };
            if placed.at == GONE
                || comments.is_empty() && lists.iter().all(|(_, list)| list.is_empty())
            {
                continue;
            }
            let from = self.out.len();
            self.out.reopen(placed.shape);
            for (key, list) in lists {
                self.attached_comments(key, list);
            }
            if !comments.is_empty() {
                self.program_comments(comments);
            }
            let shape = self.out.close_reopened();
            self.out.reshape(placed.at, shape);
            insertions.push((placed.close, placed.closed * 2, self.out.cut(from)));
        }
        let mut wrapper = attached.map_or(0, |attached| attached.types);
        for (index, pairs) in parentheses {
            let first = wrapper;
            wrapper += pairs.len();
            let placed = self.placed[*index as usize];
            if placed.at == GONE {
                continue;
            }
            // Each pair becomes a node around it, whose type and position the tokens before
            // and after the node's are.
            let (mut before, mut after) = (Vec::new(), Vec::new());
            for (wrapper, &[pair_start, pair_end]) in (first..).zip(pairs) {
                let from = self.out.len();
                self.out.reopen(0);
                self.key("type").kind(TYPE_PARENTHESES);
                self.key("typeAnnotation");
                self.position(pair_start, pair_end, true);
                if let Some(attached) = attached {
                    self.attached_comments("leadingComments", &attached.leading[wrapper]);
                    self.attached_comments("trailingComments", &attached.trailing[wrapper]);
                }
                let shape = self.out.close_reopened();
                let written = self.out.cut(from);
                before.splice(0..0, [self.out.object_of(shape), written[0]]);
                after.extend_from_slice(&written[1..]);
            }
            insertions.push((placed.at, placed.opened * 2, before));
            insertions.push((placed.end, placed.closed * 2 + 1, after));
        }
        self.out.splice(start, insertions);
    }
}
