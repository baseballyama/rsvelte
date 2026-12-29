//! The official `parse(source, { modern: true })`: the component's modern AST, as JSON.

mod comments;
mod element;
mod estree;
mod options;
mod parentheses;
mod shape;
mod stylesheet;
mod template;
pub(crate) mod transfer;

use comments::Comment;
use estree::{Reading, Writer};
use oxc_estree::ESTree;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::performance::stack::for_text;
use rsvelte_kernel::source::positions::{LineBreaks, LineColumn, LineIndex, Span};
use rsvelte_svelte_syntax::syntax_tree::{
    Component, Range, Script, TemplateNode, decode_attribute, tag_attribute_end,
};

/// A modern AST.
#[derive(Debug)]
pub struct SyntaxTree {
    pub transfer: transfer::Transfer,
    /// Of the source, in bytes, which bounds how deep the tree nests.
    source_length: usize,
}

impl SyntaxTree {
    /// The tree as the official parser's JSON.
    #[must_use]
    pub fn json(&self) -> String {
        for_text(self.source_length, || self.transfer.json())
    }
}

/// The modern AST of `source`, read by the loose parser for an editor when `loose`.
///
/// # Errors
///
/// What the official parser rejects.
pub fn parse(source: &str, loose: bool) -> Result<SyntaxTree, Diagnostic> {
    for_text(source.len(), || parse_component(source, loose))
}

fn parse_component(source: &str, loose: bool) -> Result<SyntaxTree, Diagnostic> {
    let parsed = if loose {
        rsvelte_svelte_syntax::parse::parse_loose(source)
    } else {
        rsvelte_svelte_syntax::parse::parse(source)
    };
    let component = rsvelte_svelte_semantic::javascript_error::read(parsed, loose)?;
    Ok(print(source, &component))
}

/// The modern AST of `component`, parsed from `source`.
pub(crate) fn print(source: &str, component: &Component) -> SyntaxTree {
    let svelte_lines = Lines::new(source, LineBreaks::Newline);
    let acorn_lines = Lines::new(source, LineBreaks::Ecmascript);
    let comments = javascript_comments(source, component);
    let typescript = component.checked_as_typescript(source);
    let mut printer = Printer {
        source,
        component,
        lines: &svelte_lines,
        comments: &comments,
        stylesheet_comment_positions: Vec::new(),
        out: Writer::new(
            source,
            &comments,
            &acorn_lines,
            &svelte_lines,
            &component.tokens,
            typescript,
        ),
    };
    printer.root();
    printer.out.finish()
}

/// The lines of a component, counted after its byte order mark, which svelte removes before it
/// parses.
struct Lines {
    index: LineIndex,
    /// Where the text svelte reads starts, in bytes.
    start: u32,
    /// The line of the offset asked last: nodes are written nearly in document order.
    line: std::cell::Cell<usize>,
}

impl Lines {
    fn new(source: &str, breaks: LineBreaks) -> Self {
        let text = source.strip_prefix('\u{feff}').unwrap_or(source);
        Self {
            index: LineIndex::with_breaks(text, breaks),
            start: (source.len() - text.len()) as u32,
            line: std::cell::Cell::new(0),
        }
    }

    fn line_column(&self, byte: u32) -> LineColumn {
        let mut line = self.line.get();
        let at = self
            .index
            .line_column_from(byte.saturating_sub(self.start), &mut line);
        self.line.set(line);
        at
    }

    /// Where the line of `byte` starts, in bytes of the component.
    fn line_start(&self, byte: u32) -> u32 {
        let line = self.index.line(byte.saturating_sub(self.start));
        let span = self.index.line_span(line).expect("a line of the text");
        span.start_offset + self.start
    }
}

/// Where an acorn parse of a JavaScript part starts reading. acorn counts its lines from the last
/// `\n` before that point, at the line its caller gives there, and then at each ECMAScript line
/// terminator it reads.
#[derive(Clone, Copy)]
struct Origin {
    /// In bytes.
    at: u32,
    /// The line of `at`, counted at every ECMAScript line terminator of the component.
    at_line: u32,
    /// The line acorn gives the start of the `\n` line of `at`, and where that line starts, in
    /// UTF-16 code units.
    line: u32,
    line_start: u32,
}

impl Origin {
    /// The origin of a component whose only line terminator is `\n`, where acorn places every
    /// byte as the component's lines do.
    const PLAIN: Self = Self {
        at: 0,
        at_line: 0,
        line: 0,
        line_start: 0,
    };

    /// Whether `\n` is the only line terminator: acorn's lines break at every `\n` too.
    const fn plain(acorn: &Lines, svelte: &Lines) -> bool {
        acorn.index.line_count() == svelte.index.line_count()
    }

    /// For a script, svelte gives acorn the text before it as spaces and newlines, so the line
    /// counts only `\n`. For a template part, acorn counts every terminator before the line.
    fn new(at: u32, acorn: &Lines, svelte: &Lines, script: bool) -> Self {
        if Self::plain(acorn, svelte) {
            return Self::PLAIN;
        }
        let start = svelte.line_start(at);
        let begins = acorn.line_column(start);
        Self {
            at,
            at_line: acorn.line_column(at).line,
            line: if script {
                svelte.line_column(start).line
            } else {
                begins.line
            },
            line_start: begins.character,
        }
    }

    /// The place acorn gives `byte`, which `acorn` places as if the parse read the component from
    /// its start. The parse does not read a byte before it, such as an HTML comment before a
    /// script, which keeps that place.
    fn place(self, byte: u32, acorn: &Lines) -> LineColumn {
        let at = acorn.line_column(byte);
        if byte < self.at {
            at
        } else if at.line > self.at_line {
            LineColumn {
                line: self.line + at.line - self.at_line,
                ..at
            }
        } else {
            LineColumn {
                line: self.line,
                column: at.character - self.line_start,
                character: at.character,
            }
        }
    }
}

/// Every JavaScript comment of the component, in document order.
fn javascript_comments(source: &str, component: &Component) -> Vec<Comment> {
    let mut comments = Vec::new();
    for script in [&component.instance, &component.module]
        .into_iter()
        .flatten()
    {
        let program = component.javascript.get_program(script.program);
        let padded = script.content.start_offset;
        comments.extend(program.comments.iter().map(|comment| {
            let span = Span::new(comment.span.start, comment.span.end);
            Comment::new(source, span, comment.is_block(), padded)
        }));
    }
    comments.extend(component.javascript.comments().iter().map(|comment| {
        let span = Span::new(comment.span.start, comment.span.end);
        Comment::new(source, span, comment.is_block(), 0)
    }));
    let in_tags = component.tag_comments.iter();
    comments.extend(in_tags.map(|&span| Comment::in_tag(source, span)));
    comments.sort_by_key(|comment| comment.span.start_offset);
    comments
}

struct Printer<'a> {
    source: &'a str,
    component: &'a Component,
    comments: &'a [Comment],
    /// For each comment of the style sheet being written, its place in the value svelte read it
    /// in, when it is in a declaration's value or an at-rule's prelude.
    stylesheet_comment_positions: Vec<Option<u32>>,
    /// Lines as svelte's locator counts them, at `\n` only.
    lines: &'a Lines,
    out: Writer<'a>,
}

/// Where a node is: for the type an element's name gives it, and for how a text decodes.
#[derive(Clone, Copy, Default)]
struct Place {
    in_head: bool,
    in_shadow_root: bool,
    /// In a `<textarea>`, whose text svelte decodes as an attribute value's.
    in_textarea: bool,
}

impl<'a> Printer<'a> {
    fn text(&self, span: Span) -> &'a str {
        span.text(self.source)
    }

    fn character(&self, byte: u32) -> u32 {
        self.lines.line_column(byte).character
    }

    /// An element's or block's `start` and `end`. svelte leaves the end of each node the
    /// component ends inside at -1, but for the innermost one, which ends with the component.
    fn node_span(&mut self, node: u32, span: Span) {
        let outer = self.component.left_open.get(1..).unwrap_or_default();
        if outer.contains(&node) {
            let start = self.character(span.start_offset);
            self.out.key("start").number(start);
            self.out.key("end").unended();
        } else {
            self.span(span);
        }
    }

    fn span(&mut self, span: Span) {
        let (start, end) = (
            self.character(span.start_offset),
            self.character(span.end_offset),
        );
        self.out.key("start").number(start);
        self.out.key("end").number(end);
    }

    fn root(&mut self) {
        let component = self.component;
        let nodes: Vec<_> = component
            .children(component.root)
            .iter()
            .copied()
            .filter(|&node| !self.is_options(node))
            .collect();
        self.out.object();
        self.out.key("css");
        match &component.style {
            Some(style) => self.stylesheet(style),
            None => self.out.null(),
        }
        self.out.key("js").array().end();
        // The official parser places the root over the whole source.
        self.out.key("start").number(0);
        let end = self.character(self.source.len() as u32);
        self.out.key("end").number(end);
        self.out.key("type").kind("Root");
        self.out.key("fragment");
        self.fragment(&nodes, Place::default());
        self.out.key("options");
        self.options();
        self.out.key("comments");
        // The scripts come after the list, which places their comments as their parses do.
        for script in component.scripts() {
            let (start, end) = (script.content.start_offset, script.content.end_offset);
            let read = self
                .comments
                .partition_point(|c| c.span.start_offset < start)
                ..self.comments.partition_point(|c| c.span.start_offset < end);
            let origin = self.out.origin(start, true);
            self.out.read_comments(read, origin);
        }
        self.out.comments();
        if let Some(script) = &component.instance {
            self.out.key("instance");
            self.script(script, "default");
        }
        if let Some(script) = &component.module {
            self.out.key("module");
            self.script(script, "module");
        }
        self.out.end();
    }

    fn is_options(&self, node: u32) -> bool {
        matches!(
            self.component.node(node),
            TemplateNode::Element { name, .. } if self.text(*name) == "svelte:options"
        )
    }

    fn script(&mut self, script: &Script, context: &str) {
        self.out.object();
        self.out.key("type").kind("Script");
        self.span(script.span);
        self.out.key("context").string(context);
        self.out.key("content");
        let program = self.component.javascript.get_program(script.program);
        let content_end = script.content.end_offset;
        // svelte attaches the comments read inside the script, not the earlier parts'.
        let starts_before = |at: u32| move |comment: &Comment| comment.span.start_offset < at;
        let candidates = self
            .comments
            .partition_point(starts_before(script.content.start_offset))
            ..self.comments.partition_point(starts_before(content_end));
        let mut markup_comments: Vec<_> = self
            .comments_before(script.span.start_offset, false)
            .into_iter()
            .map(|(span, data)| (span, data.text(self.source)))
            .collect();
        markup_comments.reverse();
        self.out.program(
            program,
            script.typescript,
            self.character(script.content.start_offset),
            self.character(content_end),
            script.span,
            content_end,
            Reading {
                candidates,
                origin: self.out.origin(script.content.start_offset, true),
                expression: None,
            },
            markup_comments,
            self.component.javascript.get_program_tokens(script.program),
        );
        self.out.key("attributes");
        self.tag_attributes(&script.attributes);
        self.out.end();
    }

    /// The attributes of a `<script>` or `<style>` tag, each a name and its text.
    fn tag_attributes(&mut self, attributes: &[(Span, Option<Span>)]) {
        self.out.array();
        for &(name, value) in attributes {
            self.out.object();
            self.out.key("type").kind("Attribute");
            let end = tag_attribute_end(self.source, (name, value));
            self.span(Span::new(name.start_offset, end));
            self.out.key("name").string(name.text(self.source));
            self.name_location(name);
            self.out.key("value");
            match value {
                None => self.out.boolean(true),
                Some(value) => {
                    self.out.array().object();
                    self.span(value);
                    self.out.key("type").kind("Text");
                    let raw = self.text(value);
                    self.out.key("raw").string(raw);
                    self.out.key("data").string(&decode_attribute(raw));
                    self.out.end().end();
                }
            }
            self.out.end();
        }
        self.out.end();
    }

    fn name_location(&mut self, name: Span) {
        let (start, end) = (
            self.lines.line_column(name.start_offset),
            self.lines.line_column(name.end_offset),
        );
        self.out.key("name_loc").places(&start, &end, true);
    }

    fn fragment(&mut self, nodes: &[u32], place: Place) {
        self.out.object();
        self.out.key("type").kind("Fragment");
        self.out.key("nodes").array();
        for &node in nodes {
            self.node(node, place);
        }
        self.out.end().end();
    }

    fn range(&mut self, range: Range, place: Place) {
        let nodes = self.component.children(range).to_vec();
        self.fragment(&nodes, place);
    }

    fn optional_range(&mut self, range: Range, place: Place) {
        match range.present() {
            Some(range) => self.range(range, place),
            None => self.out.null(),
        }
    }

    fn expression(&mut self, expression: rsvelte_typescript_tree::ExpressionIdentifier) {
        let expression = self.component.javascript.get_expression(expression);
        self.read_expression(expression, None, 0);
    }

    /// An expression svelte reads with the parentheses around it, but for the outermost `outside`
    /// pairs. It started to read at `read`, or at the expression's own start.
    fn read_expression(
        &mut self,
        expression: &(impl ESTree + oxc_span::GetSpan),
        read: Option<u32>,
        outside: usize,
    ) {
        // Parentheses only place comments, and the start of the read where lines need it.
        let span = if self.comments.is_empty() && self.out.plain() {
            expression.span()
        } else {
            self.out.with_parentheses(expression.span(), outside)
        };
        let reading = self.reading(span, read, Some(span));
        self.out.javascript(expression, reading);
    }

    /// A JavaScript part of the template, with the comments acorn reads around it.
    fn javascript(&mut self, node: &(impl ESTree + oxc_span::GetSpan)) {
        self.javascript_read(node, None);
    }

    /// A part that one acorn read starting at `read` holds with others, as svelte reads the
    /// parameters of a snippet.
    fn javascript_read(&mut self, node: &(impl ESTree + oxc_span::GetSpan), read: Option<u32>) {
        let reading = self.reading(node.span(), read, None);
        self.out.javascript(node, reading);
    }

    /// How svelte reads the part at `span`, from `read` or from its own start.
    fn reading(
        &self,
        span: oxc_span::Span,
        read: Option<u32>,
        expression: Option<oxc_span::Span>,
    ) -> Reading {
        let candidates =
            (self.out.enclosed_candidates()).unwrap_or_else(|| self.comments_around(span));
        let read = read.unwrap_or_else(|| self.read_start(span, candidates.clone()));
        Reading {
            origin: self.out.origin(read, false),
            candidates,
            expression,
        }
    }

    /// Parts that `write` writes as children of a node at `span`, which the acorn read from
    /// `read`, or from its own start, returns and svelte drops: the comments before its start are
    /// its own. `write` gets where the read started.
    fn enclosed(
        &mut self,
        span: oxc_span::Span,
        read: Option<u32>,
        write: impl FnOnce(&mut Self, u32),
    ) {
        let candidates = self.comments_around(span);
        let read = read.unwrap_or_else(|| self.read_start(span, candidates.clone()));
        self.out
            .read_comments(candidates.clone(), self.out.origin(read, false));
        let first = candidates.start
            + self.comments[candidates.clone()]
                .partition_point(|comment| comment.span.start_offset < span.start);
        let outer = self.out.enclose(Some(estree::Enclosing {
            candidates: (first, candidates.end),
            end: span.end,
        }));
        write(self, read);
        self.out.enclose(outer);
    }

    /// Where acorn starts to read a part by itself: at its first comment or token.
    fn read_start(&self, span: oxc_span::Span, comments: std::ops::Range<usize>) -> u32 {
        let first = self.comments[comments].first().map(|c| c.span.start_offset);
        first.map_or(span.start, |comment| comment.min(span.start))
    }

    /// The comments inside `span` and those only whitespace apart from it.
    fn comments_around(&self, span: oxc_span::Span) -> std::ops::Range<usize> {
        let comments = self.comments;
        let blank = |text: &str| text.chars().all(char::is_whitespace);
        let mut start = comments.partition_point(|comment| comment.span.start_offset < span.start);
        let mut edge = span.start;
        while start > 0
            && blank(&self.source[comments[start - 1].span.end_offset as usize..edge as usize])
        {
            start -= 1;
            edge = comments[start].span.start_offset;
        }
        let mut end = comments.partition_point(|comment| comment.span.start_offset < span.end);
        let mut edge = span.end;
        while end < comments.len()
            && blank(&self.source[edge as usize..comments[end].span.start_offset as usize])
        {
            edge = comments[end].span.end_offset;
            end += 1;
        }
        start..end
    }

    /// The HTML comments before a top-level tag at `start`, nearest first, each span and text,
    /// across whitespace. svelte stops at the first for a `<style>`, and at a gap between nodes,
    /// where another script or style is.
    fn comments_before(&self, start: u32, first_only: bool) -> Vec<(Span, Span)> {
        let component = self.component;
        let before = component
            .children(component.root)
            .iter()
            .map(|&node| component.node(node))
            .filter(|node| node.span().end_offset <= start);
        let mut comments = Vec::new();
        let mut next_start = start;
        for node in before.rev() {
            if node.span().end_offset != next_start {
                break;
            }
            next_start = node.span().start_offset;
            match *node {
                TemplateNode::Comment { span, data } => {
                    comments.push((span, data));
                    if first_only {
                        break;
                    }
                }
                TemplateNode::Text { span } if self.text(span).trim().is_empty() => {}
                _ => break,
            }
        }
        comments
    }
}

#[cfg(test)]
mod tests;
