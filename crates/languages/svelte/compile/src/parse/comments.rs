//! JavaScript comments, and the nodes svelte's parser attaches them to.
//!
//! svelte walks each tree acorn reads before it leaves the tree, giving a node the comments
//! before it and, on the way back, the comment after it. [`attach`] walks the [`Shape`] of the
//! tree as written the way svelte walks acorn's, with the wrappers svelte takes out after.

use std::collections::VecDeque;
use std::ops::Range;

use rsvelte_kernel::source::positions::Span;

use super::shape::{PARENTHESES, Shape, Shaped, listed};

/// A comment as svelte keeps it.
pub(super) struct Comment {
    pub(super) span: Span,
    pub(super) block: bool,
    pub(super) value: String,
    /// Between the attributes of a tag, where svelte reads it itself.
    pub(super) in_tag: bool,
}

impl Comment {
    /// `source`'s comment at `span`, with svelte's value: a block comment over several lines loses
    /// the indentation of its first line on every line. `padded` is where a script's content
    /// starts: svelte reads a script with the text before it turned into spaces.
    pub(super) fn new(source: &str, span: Span, block: bool, padded: u32) -> Self {
        let text = span.text(source);
        let value = if block {
            &text[2..text.len() - 2]
        } else {
            &text[2..]
        };
        let value = if block && value.contains('\n') {
            let start = span.start_offset as usize;
            let line = source[..start].rfind('\n').map_or(0, |at| at + 1);
            let mut indentation = String::new();
            for (at, c) in source[line..].char_indices() {
                let at = line + at;
                if at < padded as usize {
                    // A character before the script, which svelte reads as spaces.
                    indentation.extend(std::iter::repeat_n(' ', c.len_utf16()));
                } else if matches!(c, ' ' | '\t') {
                    indentation.push(c);
                } else {
                    break;
                }
            }
            strip_line_starts(value, &indentation)
        } else {
            value.to_owned()
        };
        Self {
            span,
            block,
            value,
            in_tag: false,
        }
    }

    /// `source`'s comment at `span` between the attributes of a tag, which svelte keeps as
    /// written.
    pub(super) fn in_tag(source: &str, span: Span) -> Self {
        let text = span.text(source);
        let block = text.starts_with("/*");
        let value = if block {
            text[2..].strip_suffix("*/").unwrap_or_else(|| &text[2..])
        } else {
            &text[2..]
        };
        Self {
            span,
            block,
            value: value.to_owned(),
            in_tag: true,
        }
    }
}

/// `value` without `prefix` at the start of each of its lines, as `/^prefix/gm` removes it.
fn strip_line_starts(value: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    loop {
        rest = rest.strip_prefix(prefix).unwrap_or(rest);
        let Some(at) = rest.find(['\n', '\r', '\u{2028}', '\u{2029}']) else {
            out.push_str(rest);
            return out;
        };
        let terminator = rest[at..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&rest[..at + terminator]);
        rest = &rest[at + terminator..];
    }
}

/// The comments of each node of a shape, by the order the serializer opens the nodes. The
/// wrappers are after them.
pub(super) struct Attached {
    pub(super) leading: Vec<Vec<usize>>,
    pub(super) trailing: Vec<Vec<usize>>,
    /// The first of the parentheses around types, which are the last wrappers.
    pub(super) types: usize,
    /// The first candidate left for what follows the shape.
    pub(super) rest: usize,
}

/// Attaches `candidates`, indices into `comments` in document order, to `shape`'s nodes.
/// `enclosing_end` is the end of the node acorn read around the shape's root, which svelte drops
/// after its walk, as a `{@debug}` tag's sequence or a snippet's parameters.
pub(super) fn attach(
    shape: &Shape,
    comments: &[Comment],
    candidates: Range<usize>,
    enclosing_end: Option<u32>,
    source: &str,
) -> Attached {
    let end = candidates.end;
    let count = shape.nodes.len();
    let mut children = vec![Vec::new(); count];
    let written = shape.written();
    let mut root = 0;
    for mut index in 0..written as u32 {
        if shape.nodes[index as usize].is_left_out {
            continue;
        }
        // A wrapper takes the place of what it wraps among the parent's children.
        while let Some(parent) = shape.nodes[index as usize].parent {
            children[parent as usize].push(index);
            if (parent as usize) < written {
                break;
            }
            index = parent;
        }
        if shape.nodes[index as usize].parent.is_none() {
            root = index;
        }
    }
    let mut walk = Walk {
        nodes: &shape.nodes,
        children,
        comments,
        source,
        enclosing_end,
        queue: candidates.collect(),
        attached: Attached {
            leading: vec![Vec::new(); count],
            trailing: vec![Vec::new(); count],
            types: count - shape.types(),
            rest: end,
        },
    };
    if count > 0 {
        walk.visit(root);
        let node = &shape.nodes[root as usize];
        if enclosing_end.is_none()
            && let Some(&first) = walk.queue.front()
            && (comments[first].span.start_offset >= node.end || node.kind == "Program")
        {
            let rest: Vec<_> = walk.queue.drain(..).collect();
            walk.attached.trailing[root as usize].extend(rest);
        }
    }
    let Walk {
        mut attached,
        children,
        queue,
        ..
    } = walk;
    attached.rest = queue.front().copied().unwrap_or(end);
    // The wrappers of a node are in order from the innermost out.
    for wrapper in (written..attached.types).rev() {
        if shape.nodes[wrapper].kind == PARENTHESES {
            let leading = std::mem::take(&mut attached.leading[wrapper]);
            let trailing = std::mem::take(&mut attached.trailing[wrapper]);
            let inner = children[wrapper][0] as usize;
            attached.leading[inner].splice(0..0, leading);
            attached.trailing[inner].extend(trailing);
        }
    }
    attached
}

/// Whether [`walk_order`] moves a field of a node of `kind`.
fn is_reordered(kind: &str) -> bool {
    matches!(
        kind,
        "ArrowFunctionExpression"
            | "FunctionExpression"
            | "TemplateLiteral"
            | "SwitchCase"
            | "LabeledStatement"
            | "CallExpression"
            | "TaggedTemplateExpression"
            | "MethodDefinition"
            | "PropertyDefinition"
    )
}

/// When svelte walks the field `key` of a node of `kind`: acorn's parser sets some fields in
/// another order than oxc writes them. `generic` is whether the function starts before its type
/// parameters, which acorn then sets first.
fn walk_order(kind: &str, key: &str, generic: bool) -> u8 {
    match (kind, key) {
        ("ArrowFunctionExpression", "returnType") if !generic => 0,
        ("ArrowFunctionExpression" | "FunctionExpression", "typeParameters") if !generic => 2,
        ("TemplateLiteral", "quasis")
        | ("SwitchCase", "test")
        | ("LabeledStatement", "label")
        | ("CallExpression" | "TaggedTemplateExpression", "typeArguments")
        | ("MethodDefinition", "value") => 2,
        ("MethodDefinition" | "PropertyDefinition", "decorators") => 3,
        _ => 1,
    }
}

struct Walk<'a> {
    nodes: &'a [Shaped],
    children: Vec<Vec<u32>>,
    comments: &'a [Comment],
    source: &'a str,
    enclosing_end: Option<u32>,
    queue: VecDeque<usize>,
    attached: Attached,
}

impl Walk<'_> {
    const fn start(&self, comment: usize) -> u32 {
        self.comments[comment].span.start_offset
    }

    fn visit(&mut self, index: u32) {
        let node = &self.nodes[index as usize];
        while let Some(&comment) = self.queue.front()
            && self.start(comment) < node.start
        {
            self.queue.pop_front();
            self.attached.leading[index as usize].push(comment);
        }
        // The rest of the walk only attaches comments.
        if self.queue.is_empty() {
            return;
        }
        let mut children = std::mem::take(&mut self.children[index as usize]);
        if children.len() > 1 && is_reordered(node.kind) {
            let child = |&child: &u32| &self.nodes[child as usize];
            let generic = (children.iter().map(child))
                .any(|child| child.key == "typeParameters" && child.start > node.start);
            children.sort_by_key(|index| walk_order(node.kind, child(index).key, generic));
        }
        for &child in &children {
            self.visit(child);
        }
        self.children[index as usize] = children;
        let Some(&next) = self.queue.front() else {
            return;
        };
        let parent = node.parent.map(|parent| &self.nodes[parent as usize]);
        if parent.map_or(self.enclosing_end, |parent| Some(parent.end)) == Some(node.end) {
            return;
        }
        let last = parent.is_some_and(|parent| {
            listed(parent.kind) == Some(node.key)
                && node.place.is_some_and(|place| place + 1 == parent.length)
        });
        if let Some(parent) = parent
            && last
        {
            // The last node of a body takes every comment up to the body's end.
            while let Some(&comment) = self.queue.front()
                && self.start(comment) < parent.end
            {
                self.queue.pop_front();
                self.attached.trailing[index as usize].push(comment);
            }
        } else if node.end <= self.start(next) {
            let between = &self.source[node.end as usize..self.start(next) as usize];
            if between
                .bytes()
                .all(|b| matches!(b, b',' | b')' | b' ' | b'\t'))
            {
                self.queue.pop_front();
                self.attached.trailing[index as usize] = vec![next];
            }
        }
    }
}

#[cfg(test)]
mod tests;
