//! The `ESTree` of a JavaScript part as the official parser writes it: acorn's, with the nodes of
//! `@sveltejs/acorn-typescript` for types, positions in UTF-16 code units and a `loc` on every
//! node.
//!
//! oxc's serializer walks the tree and writes its fields through [`Writer`], which renames, moves
//! and leaves out the fields where acorn's tree differs from oxc's.

use oxc_estree::{CompactFormatter, ESTree};
use oxc_parser::Token;
use oxc_span::GetSpan;
use rsvelte_kernel::source::tokens::Tokens;
use rsvelte_svelte_syntax::syntax_tree::TokenType;

use super::comments::{Comment, attach};
use super::parentheses::{PartTokens, parenthesized, wrap_expressions};
use super::shape::Shape;
use super::transfer::{Builder, Mark};
use super::{Lines, Origin};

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
    /// The nodes of the part being written that acorn-typescript ends at an `{#each}` context.
    stretch: Option<Stretch>,
    source: &'w str,
    /// Every JavaScript comment, in document order.
    comments: &'w [Comment],
    /// The shape of the part being written, when it has comments or types that may be in
    /// parentheses.
    shape: Option<Shape>,
    /// The last part's, whose memory the next one takes.
    spare_shape: Shape,
    /// Where each node of that part is written, in the order of [`Self::shape`]'s nodes.
    placed: Vec<splice::Placed>,
    /// Counts the openings and closings of that part's nodes.
    clock: u32,
    /// The HTML comments before the script whose program is being written, in source order.
    program_comments: Vec<(rsvelte_kernel::source::positions::Span, &'w str)>,
    /// The tokens the part is among, which place the parentheses of its types.
    tokens: PartTokens<'w>,
    /// How many nodes of the part were opened.
    seen: u32,
    /// The field the next node is in, and its place when the field is a list.
    slot: (&'static str, Option<u32>),
    types: serializer::Types,
    /// The next node is a class method's function.
    hoist: bool,
    /// The type parameters a class method's function wrote, for the method to write.
    hoisted: Option<splice::Hoisted>,
    /// The span of the type parameters written last, in bytes.
    type_parameters: [u32; 2],
    /// Where the parse of the part being written started.
    origin: Origin,
    /// Where the parse that read each comment started, once a part offers it.
    comment_origins: Vec<Option<Origin>>,
    /// Where the pattern of a [`TypedPattern`] ends, while one is written.
    pattern_end: Option<u32>,
    /// The node acorn read around the parts being written, which the output drops.
    enclosing: Option<Enclosing>,
}

/// How svelte read a JavaScript part.
pub(super) struct Reading {
    /// The comments it attaches to the part, of [`Writer::comments`].
    pub(super) candidates: std::ops::Range<usize>,
    /// Where the read started.
    pub(super) origin: Origin,
    /// The span of an expression, whose parentheses svelte keeps until it attached the comments.
    pub(super) expression: Option<oxc_span::Span>,
}

/// A node svelte drops after attaching comments to its children, which therefore share its
/// comments and end inside it.
#[derive(Clone, Copy)]
pub(super) struct Enclosing {
    /// The comments not yet attached, from the first after its start.
    pub(super) candidates: (usize, usize),
    pub(super) end: u32,
}

/// The nodes of an `{#each}` expression that end where upstream's TypeScript parser ended the
/// assertion it read on the context: each that holds the asserted operand.
#[derive(Clone, Copy)]
pub(super) struct Stretch {
    /// The expression, whose `end` svelte sets again, to the operand's.
    pub(super) root: u32,
    /// Where the expression ends in the tree.
    pub(super) from: u32,
    pub(super) operand: rsvelte_kernel::source::positions::Span,
    pub(super) to: u32,
}

impl Stretch {
    /// The `end` and the end of the `loc` upstream gives the node at `[start, end)`, if it is one
    /// of these.
    fn ends(self, start: u32, end: u32) -> Option<(u32, u32)> {
        let operand = (self.operand.start_offset, self.operand.end_offset);
        if end != self.from || start > operand.0 || (start, end) == operand {
            return None;
        }
        // svelte sets the expression's `end` again, but not its `loc`.
        let written = if start == self.root {
            operand.1
        } else {
            self.to
        };
        Some((written, self.to))
    }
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
        tokens: &'w Tokens<TokenType>,
        typescript: bool,
    ) -> Self {
        Self {
            source,
            comments,
            shape: None,
            spare_shape: Shape::default(),
            placed: Vec::new(),
            clock: 0,
            program_comments: Vec::new(),
            tokens: PartTokens::Template(tokens),
            seen: 0,
            slot: ("", None),
            types: serializer::Types::new(),
            hoist: false,
            hoisted: None,
            type_parameters: [0, 0],
            origin: Origin::PLAIN,
            comment_origins: if Origin::plain(lines, svelte_lines) {
                Vec::new()
            } else {
                vec![None; comments.len()]
            },
            pattern_end: None,
            enclosing: None,
            out: Builder::new(source.len()),
            formatter: CompactFormatter,
            lines,
            svelte_lines,
            typescript,
            program: None,
            stretch: None,
        }
    }

    /// Ends the nodes of `stretch` where acorn-typescript does, until it is set again.
    pub(super) const fn stretch(&mut self, stretch: Option<Stretch>) {
        self.stretch = stretch;
    }

    pub(super) fn finish(self) -> super::SyntaxTree {
        super::SyntaxTree {
            transfer: self.out.finish(),
            source_length: self.source.len(),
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

    /// Makes the parts written next children of `enclosing`, and gives the one before.
    pub(super) const fn enclose(&mut self, enclosing: Option<Enclosing>) -> Option<Enclosing> {
        std::mem::replace(&mut self.enclosing, enclosing)
    }

    /// The comments left for the parts of the node written around them, if there is one.
    pub(super) fn enclosed_candidates(&self) -> Option<std::ops::Range<usize>> {
        self.enclosing
            .map(|enclosing| enclosing.candidates.0..enclosing.candidates.1)
    }

    /// Whether every read places its lines as the component does, wherever it starts.
    pub(super) const fn plain(&self) -> bool {
        Origin::plain(self.lines, self.svelte_lines)
    }

    /// Where an acorn parse that starts reading at `at` places what it reads.
    pub(super) fn origin(&self, at: u32, script: bool) -> Origin {
        Origin::new(at, self.lines, self.svelte_lines, script)
    }

    /// Places the `comments` as the parse that starts at `origin` read them.
    pub(super) fn read_comments(&mut self, comments: std::ops::Range<usize>, origin: Origin) {
        // A plain component keeps no origins: every comment takes its own place.
        if let Some(origins) = self.comment_origins.get_mut(comments) {
            origins.fill(Some(origin));
        }
    }

    /// `span` with the parentheses around it, but for the outermost `outside` pairs.
    pub(super) fn with_parentheses(&self, span: oxc_span::Span, outside: usize) -> oxc_span::Span {
        let pairs = self.tokens.pairs(span.start, span.end);
        let inside = pairs.len().saturating_sub(outside);
        pairs[..inside]
            .last()
            .map_or(span, |&[start, end]| oxc_span::Span::new(start, end))
    }

    /// A JavaScript part, with the comments svelte attaches to it.
    pub(super) fn javascript(&mut self, node: &impl ESTree, reading: Reading) {
        let Reading {
            candidates,
            origin,
            expression,
        } = reading;
        self.origin = origin;
        self.read_comments(candidates.clone(), origin);
        // A part with comments, or with types that may be in parentheses, needs its shape, which
        // places them once the part is written.
        let typed = self.typescript;
        if !candidates.is_empty() || typed {
            self.shape = Some(std::mem::take(&mut self.spare_shape));
        }
        let start = self.out.len();
        self.seen = 0;
        self.serialized(node);
        let Some(mut shape) = self.shape.take() else {
            return;
        };
        let parentheses = if typed {
            parenthesized(&shape, self.tokens)
        } else {
            Vec::new()
        };
        let enclosing_end = self.enclosing.map(|enclosing| enclosing.end);
        let attached = (!candidates.is_empty()).then(|| {
            if let Some(read) = expression {
                wrap_expressions(&mut shape, self.tokens, read);
            }
            if let Some(stretch) = self.stretch {
                shape.wrap_assertion(stretch.operand, stretch.to);
            }
            shape.wrap_types(&parentheses);
            attach(
                &shape,
                self.comments,
                candidates,
                enclosing_end,
                self.source,
            )
        });
        if let (Some(enclosing), Some(attached)) = (&mut self.enclosing, &attached) {
            enclosing.candidates.0 = attached.rest;
        }
        shape.clear();
        self.spare_shape = shape;
        let program_comments = std::mem::take(&mut self.program_comments);
        if attached.is_none() && parentheses.is_empty() && program_comments.is_empty() {
            self.placed.clear();
            return;
        }
        self.splice(start, attached.as_ref(), &parentheses, &program_comments);
        self.placed.clear();
    }

    /// [`Self::javascript`] for a pattern with a type, which svelte adds after acorn placed the
    /// pattern: the `loc` leaves the type out, and the type has none.
    pub(super) fn typed_pattern(&mut self, pattern: &TypedPattern<'_, '_>, reading: Reading) {
        self.pattern_end = Some(pattern.pattern.span().end);
        self.javascript(pattern, reading);
        self.pattern_end = None;
    }

    /// The HTML comments before a script, which svelte gives its program.
    fn program_comments(&mut self, comments: &[(rsvelte_kernel::source::positions::Span, &str)]) {
        self.key("leadingComments").array();
        for (span, value) in comments {
            self.object().key("type").kind("Line");
            self.key("value").string(value);
            self.position(span.start_offset, span.end_offset, false);
            self.end();
        }
        self.end();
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
            let place = |at: u32| match self.comment_origins.get(index).copied().flatten() {
                _ if comment.in_tag => self.svelte_lines.line_column(at),
                Some(origin) => origin.place(at, self.lines),
                None => self.lines.line_column(at),
            };
            let (start, end) = (
                place(comment.span.start_offset),
                place(comment.span.end_offset),
            );
            self.key("loc").places(&start, &end, comment.in_tag);
            self.end();
        }
        self.end();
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
        reading: Reading,
        markup_comments: Vec<(rsvelte_kernel::source::positions::Span, &'w str)>,
        tokens: &'w [Token],
    ) {
        let outer = std::mem::replace(&mut self.typescript, typescript);
        self.program = Some(ProgramPosition {
            start,
            end,
            tag: [tag.start_offset, tag.end_offset],
            content_end,
        });
        self.program_comments = markup_comments;
        let template = std::mem::replace(&mut self.tokens, PartTokens::Program(tokens));
        self.javascript(program, reading);
        self.program = None;
        self.program_comments.clear();
        self.tokens = template;
        self.typescript = outer;
    }

    /// `start`, `end` and `loc` of `[start, end)`, in bytes of the component.
    fn position(&mut self, start: u32, end: u32, location: bool) {
        if let Some(stretched) = self.stretch.and_then(|s| s.ends(start, end)) {
            return self.stretched_position(start, stretched, location);
        }
        let (start, end) = (
            self.origin.place(start, self.lines),
            self.origin.place(end, self.lines),
        );
        self.key("start").number(start.character);
        self.key("end").number(end.character);
        if location {
            self.key("loc").places(&start, &end, false);
        }
    }

    /// [`Self::position`] of a node whose `end` and `loc` end apart, as one of [`Stretch`] or a
    /// [`TypedPattern`].
    fn stretched_position(&mut self, start: u32, (end, located): (u32, u32), location: bool) {
        let (origin, lines) = (self.origin, self.lines);
        let (start, end, located) = (
            origin.place(start, lines),
            origin.place(end, lines),
            origin.place(located, lines),
        );
        self.key("start").number(start.character);
        self.key("end").number(end.character);
        if location {
            self.key("loc").places(&start, &located, false);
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
        self.key("loc").places(&start, &end, false);
    }

    /// The `start` and `end` of a location, with `character` when `character` is set.
    pub(super) fn places(
        &mut self,
        start: &rsvelte_kernel::source::positions::LineColumn,
        end: &rsvelte_kernel::source::positions::LineColumn,
        character: bool,
    ) {
        let numbers =
            |at: &rsvelte_kernel::source::positions::LineColumn| [at.line, at.column, at.character];
        self.out.location(numbers(start), numbers(end), character);
    }

    /// Where the first token at or after `offset` starts.
    pub(super) fn next_token_start(&self, offset: u32) -> u32 {
        self.tokens.next_start(offset).unwrap_or(offset)
    }

    /// Where the output is, to read or take back what is written after it.
    fn mark(&self) -> Mark {
        self.out.mark()
    }
}

mod serializer;
mod splice;
mod typed_pattern;

pub(super) use typed_pattern::TypedPattern;
