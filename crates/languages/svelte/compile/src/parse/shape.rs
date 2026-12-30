//! The shape of a JavaScript part as the writer writes it: its nodes with their spans and
//! parents. oxc's serializer writes a node's span after its children, so what needs a node's span
//! before its children reads it from a first pass.

use rsvelte_kernel::source::positions::Span;

/// The wrapper svelte replaces with its expression, which takes its comments.
pub(super) const PARENTHESES: &str = "ParenthesizedExpression";
/// The node svelte keeps around a type in parentheses, with the comments of its own.
pub(super) const TYPE_PARENTHESES: &str = "TSParenthesizedType";
/// The wrapper svelte replaces with its expression, and drops with its comments.
const ASSERTION: &str = "TSAsExpression";

/// The nodes of one JavaScript part, in the order the serializer opens them.
#[derive(Default)]
pub(super) struct Shape {
    pub(super) nodes: Vec<Shaped>,
    open: Vec<u32>,
    /// How many nodes [`Self::wrap`] added after those the serializer opened.
    wrappers: usize,
    /// How many of the last wrappers are parentheses around types.
    types: usize,
}

pub(super) struct Shaped {
    /// Its `type`, as acorn names it.
    pub(super) kind: &'static str,
    /// In bytes of the component.
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) parent: Option<u32>,
    /// The parent's field it is in, and its place when the field is a list.
    pub(super) key: &'static str,
    pub(super) place: Option<u32>,
    /// The length of its [`listed`] list.
    pub(super) length: u32,
    /// Whether acorn has no such node, so no comment is attached to it.
    pub(super) is_left_out: bool,
}

impl Shape {
    pub(super) fn clear(&mut self) {
        self.nodes.clear();
        self.open.clear();
        self.wrappers = 0;
        self.types = 0;
    }

    /// How many nodes the serializer opened. The rest are wrappers.
    pub(super) const fn written(&self) -> usize {
        self.nodes.len() - self.wrappers
    }

    /// Puts a node of `kind` at `[start, end)` around the node `inner`: one that acorn read, and
    /// that svelte takes out after it attached the comments.
    pub(super) fn wrap(&mut self, inner: u32, kind: &'static str, start: u32, end: u32) {
        let wrapper = self.nodes.len() as u32;
        let inner = &mut self.nodes[inner as usize];
        let outer = Shaped {
            kind,
            start,
            end,
            parent: inner.parent.replace(wrapper),
            key: std::mem::replace(&mut inner.key, "expression"),
            place: inner.place.take(),
            length: 0,
            is_left_out: false,
        };
        self.nodes.push(outer);
        self.wrappers += 1;
    }

    /// Puts the `parentheses` around each type, by its order, after every other wrapper.
    pub(super) fn wrap_types(&mut self, parentheses: &[(u32, Vec<[u32; 2]>)]) {
        for (index, pairs) in parentheses {
            for &[start, end] in pairs {
                self.wrap(self.outermost(*index), TYPE_PARENTHESES, start, end);
                self.types += 1;
            }
        }
    }

    pub(super) const fn types(&self) -> usize {
        self.types
    }

    /// The outermost wrapper of the written node `node`, or the node itself.
    pub(super) fn outermost(&self, mut node: u32) -> u32 {
        while let Some(parent) = self.nodes[node as usize].parent
            && parent as usize >= self.written()
        {
            node = parent;
        }
        node
    }

    /// Puts back the assertion acorn read on an `{#each}` context: around `operand`, up to `end`,
    /// where the nodes that hold it end too.
    pub(super) fn wrap_assertion(&mut self, operand: Span, end: u32) {
        let is_operand =
            |node: &Shaped| (node.start, node.end) == (operand.start_offset, operand.end_offset);
        let Some(node) = self.nodes.iter().position(is_operand) else {
            return;
        };
        let node = self.outermost(node as u32);
        let mut holder = self.nodes[node as usize].parent;
        self.wrap(node, ASSERTION, self.nodes[node as usize].start, end);
        while let Some(index) = holder {
            let node = &mut self.nodes[index as usize];
            node.end = end;
            holder = node.parent;
        }
    }

    /// Leaves out the nodes from the `first`-th on, of which only a value is written.
    pub(super) fn leave_out(&mut self, first: u32) {
        for node in self.nodes.get_mut(first as usize..).unwrap_or_default() {
            node.is_left_out = true;
        }
    }

    pub(super) fn open(&mut self, kind: &'static str, key: &'static str, place: Option<u32>) {
        let index = self.nodes.len() as u32;
        self.nodes.push(Shaped {
            kind,
            start: 0,
            end: 0,
            parent: self.open.last().copied(),
            key,
            place,
            length: 0,
            is_left_out: false,
        });
        self.open.push(index);
    }

    pub(super) fn span(&mut self, start: u32, end: u32) {
        if let Some(&node) = self.open.last() {
            let node = &mut self.nodes[node as usize];
            node.start = start;
            node.end = end;
        }
    }

    pub(super) fn close(&mut self) {
        self.open.pop();
    }

    /// The list of the open node's field `key` had `length` elements.
    pub(super) fn list(&mut self, key: &str, length: u32) {
        if let Some(&node) = self.open.last() {
            let node = &mut self.nodes[node as usize];
            if Some(key) == listed(node.kind) {
                node.length = length;
            }
        }
    }
}

/// The list of a node of `kind` whose last element takes every comment up to the node's end.
pub(super) fn listed(kind: &str) -> Option<&'static str> {
    match kind {
        "BlockStatement" | "Program" => Some("body"),
        "ArrayExpression" => Some("elements"),
        "ObjectExpression" => Some("properties"),
        _ => None,
    }
}
