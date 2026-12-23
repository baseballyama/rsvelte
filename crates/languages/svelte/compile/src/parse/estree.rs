//! The `ESTree` of a JavaScript part as the official parser writes it: acorn's, with the nodes of
//! `@sveltejs/acorn-typescript` for types, positions in UTF-16 code units and a `loc` on every
//! node.
//!
//! oxc's serializer walks the tree and writes its fields through [`Writer`], which renames, moves
//! and leaves out the fields where acorn's tree differs from oxc's.

use oxc_estree::{CompactFormatter, ESTree};
use oxc_parser::Token;

use super::Lines;
use super::comments::{Attached, Comment, attach};
use super::parentheses::parenthesized;
use super::shape::Shape;
use super::transfer::{Builder, Mark};

/// Writes the AST: the component's nodes through its own methods, and each JavaScript part
/// through oxc's serializer.
pub(super) struct Writer<'w> {
    out: Builder,
    formatter: CompactFormatter,
    /// acorn counts lines at every ECMAScript line terminator.
    lines: &'w Lines,
    /// svelte's locator counts lines at `\n`, and gives a script's program its `loc`.
    svelte_lines: &'w Lines,
    typescript: bool,
    /// The position of the next `Program`, which svelte sets itself.
    program: Option<ProgramPosition>,
    source: &'w str,
    /// Every JavaScript comment, in document order.
    comments: &'w [Comment],
    /// The shape of the part being written, on the first of the two passes over a part with
    /// comments.
    shape: Option<Shape>,
    /// The comments of the nodes of the part being written, on the second pass.
    attached: Option<Attached>,
    /// The text of the HTML comment before the script whose program is being written.
    program_comment: Option<&'w str>,
    /// The tokens of the program being written, which place the parentheses of its types.
    tokens: &'w [Token],
    /// The types of the part being written in parentheses, on the second pass.
    parentheses: Vec<(u32, Vec<[u32; 2]>)>,
    /// How many nodes of the part were opened.
    seen: u32,
    /// The field the next node is in, and its place when the field is a list.
    slot: (&'static str, Option<u32>),
    /// A literal with a value JSON cannot hold was written.
    needs_revival: bool,
}

#[derive(Clone, Copy)]
struct ProgramPosition {
    start: u32,
    end: u32,
    /// The script's tag, `<script` to `</script>`.
    tag: [u32; 2],
    /// Where acorn's program ends, in bytes: at the end of the script's content.
    content_end: u32,
}

impl<'w> Writer<'w> {
    pub(super) fn new(
        source: &'w str,
        comments: &'w [Comment],
        lines: &'w Lines,
        svelte_lines: &'w Lines,
        typescript: bool,
    ) -> Self {
        Self {
            source,
            comments,
            shape: None,
            attached: None,
            program_comment: None,
            tokens: &[],
            parentheses: Vec::new(),
            seen: 0,
            slot: ("", None),
            out: Builder::new(),
            formatter: CompactFormatter,
            lines,
            svelte_lines,
            typescript,
            program: None,
            needs_revival: false,
        }
    }

    pub(super) fn finish(self) -> super::SyntaxTree {
        super::SyntaxTree {
            transfer: self.out.finish(),
            needs_revival: self.needs_revival,
        }
    }

    pub(super) fn object(&mut self) -> &mut Self {
        self.out.object();
        self
    }

    /// Closes the object or array opened last.
    pub(super) fn end(&mut self) -> &mut Self {
        self.out.end();
        self
    }

    pub(super) fn array(&mut self) -> &mut Self {
        self.out.array();
        self
    }

    pub(super) fn key(&mut self, key: &'static str) -> &mut Self {
        self.out.key(key);
        self
    }

    /// A key that is no constant, such as a name the component chose.
    pub(super) fn dynamic_key(&mut self, key: &str) -> &mut Self {
        self.out.dynamic_key(key);
        self
    }

    pub(super) fn string(&mut self, text: &str) {
        self.serialized(text);
    }

    /// A node's `type`.
    pub(super) fn kind(&mut self, kind: &'static str) {
        self.out.kind(kind);
    }

    pub(super) fn number(&mut self, number: u32) {
        self.out.integer(number);
    }

    /// The `end` svelte gives a node the component ends inside.
    pub(super) fn unended(&mut self) {
        self.out.literal("-1");
    }

    pub(super) fn boolean(&mut self, value: bool) {
        self.out.boolean(value);
    }

    pub(super) fn null(&mut self) {
        self.out.null();
    }

    /// `value` through oxc's serializer, which writes a string or number as JSON text.
    fn serialized(&mut self, value: &(impl ESTree + ?Sized)) {
        value.serialize(&mut *self);
        self.out.settle();
    }

    /// A JavaScript part, with the `candidates` of [`Self::comments`] svelte attaches to it.
    pub(super) fn javascript(&mut self, node: &impl ESTree, candidates: std::ops::Range<usize>) {
        // A part with comments, or with types that may be in parentheses, needs its shape.
        if !candidates.is_empty() || (self.typescript && !self.tokens.is_empty()) {
            self.shape = Some(Shape::default());
            self.seen = 0;
            let program = self.program;
            // The first pass only reads the shape, so its output is taken back.
            let mark = self.out.mark();
            self.serialized(node);
            self.out.truncate(mark);
            self.program = program;
            let shape = self.shape.take().expect("set above");
            if !candidates.is_empty() {
                self.attached = Some(attach(&shape, self.comments, candidates, self.source));
            }
            if self.typescript {
                self.parentheses = parenthesized(&shape, self.tokens);
            }
        }
        self.seen = 0;
        self.serialized(node);
        self.attached = None;
        self.parentheses.clear();
    }

    /// A comment as svelte attaches it to a node.
    fn attached_comment(&mut self, comment: usize) {
        self.comment_fields(comment);
        self.end();
    }

    /// A comment's object, still open.
    fn comment_fields(&mut self, comment: usize) {
        let comments = self.comments;
        let comment = &comments[comment];
        self.object().key("type");
        self.kind(if comment.block { "Block" } else { "Line" });
        self.key("value").string(comment.value.as_str());
        let (start, end) = (
            self.lines.line_column(comment.span.start_offset),
            self.lines.line_column(comment.span.end_offset),
        );
        self.key("start").number(start.character);
        self.key("end").number(end.character);
    }

    /// Every comment, as the root lists them.
    pub(super) fn comments(&mut self) {
        let comments = self.comments;
        self.array();
        for (index, comment) in comments.iter().enumerate() {
            self.comment_fields(index);
            // svelte's locator places a comment it reads itself; acorn the others.
            let lines = if comment.in_tag {
                self.svelte_lines
            } else {
                self.lines
            };
            self.key("loc").object();
            for (key, byte) in [
                ("start", comment.span.start_offset),
                ("end", comment.span.end_offset),
            ] {
                let at = lines.line_column(byte);
                self.key(key).object();
                self.key("line").number(at.line);
                self.key("column").number(at.column);
                if comment.in_tag {
                    self.key("character").number(at.character);
                }
                self.end();
            }
            self.end().end();
        }
        self.end();
    }

    /// The comments the node opened `index`-th gets, before its closing brace.
    fn node_comments(&mut self, index: u32) {
        let Some(attached) = self.attached.take() else {
            return;
        };
        for (key, list) in [
            ("leadingComments", &attached.leading[index as usize]),
            ("trailingComments", &attached.trailing[index as usize]),
        ] {
            if list.is_empty() {
                continue;
            }
            self.key(key).array();
            for &comment in list {
                self.attached_comment(comment);
            }
            self.end();
        }
        self.attached = Some(attached);
    }

    /// A script's program, which svelte places from the script's content to its end, with the
    /// `loc` of the whole tag.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is one fact svelte places it by"
    )]
    pub(super) fn program(
        &mut self,
        program: &impl ESTree,
        typescript: bool,
        start: u32,
        end: u32,
        tag: rsvelte_kernel::source::positions::Span,
        content_end: u32,
        candidates: std::ops::Range<usize>,
        markup_comment: Option<&'w str>,
        tokens: &'w [Token],
    ) {
        let outer = std::mem::replace(&mut self.typescript, typescript);
        self.program = Some(ProgramPosition {
            start,
            end,
            tag: [tag.start_offset, tag.end_offset],
            content_end,
        });
        self.program_comment = markup_comment;
        self.tokens = tokens;
        self.javascript(program, candidates);
        self.program = None;
        self.program_comment = None;
        self.tokens = &[];
        self.typescript = outer;
    }

    /// `start`, `end` and `loc` of `[start, end)`, in bytes of the component.
    fn position(&mut self, start: u32, end: u32, location: bool) {
        let (start, end) = (self.lines.line_column(start), self.lines.line_column(end));
        self.key("start").number(start.character);
        self.key("end").number(end.character);
        if location {
            self.location(start, end);
        }
    }

    fn program_position(&mut self, program: ProgramPosition) {
        let lines = self.svelte_lines;
        let (start, end) = (
            lines.line_column(program.tag[0]),
            lines.line_column(program.tag[1]),
        );
        self.key("start").number(program.start);
        self.key("end").number(program.end);
        self.location(start, end);
    }

    fn location(
        &mut self,
        start: rsvelte_kernel::source::positions::LineColumn,
        end: rsvelte_kernel::source::positions::LineColumn,
    ) {
        self.key("loc").object();
        for (key, at) in [("start", start), ("end", end)] {
            self.key(key).object();
            self.key("line").number(at.line);
            self.key("column").number(at.column);
            self.end();
        }
        self.end();
    }

    /// Where the output is, to read or take back what is written after it.
    fn mark(&self) -> Mark {
        self.out.mark()
    }
}

mod serializer;
