use oxc_ast::ast::Expression;
use oxc_formatter_core::{FormatElement, Formatter};
use rsvelte_document_printer::DocumentContext;
use rsvelte_document_printer::write::{self, Container};
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;

use super::whitespace::{ends_with_linebreak, is_collapse_ws, only_ws, starts_with_linebreak};
use super::{Cow, Printer, R, TemplateNode, TemplateNodeIdentifier, TokenType, literal_lines};

/// A child of a fragment: a template node, or, at the root under `svelteSortOrder: "none"`, a
/// `<script>` or `<style>` already printed, which the plugin prints like any other node.
#[derive(Clone, Copy)]
pub(super) enum Child {
    Node(TemplateNodeIdentifier),
    /// The index of the tag in [`super::Printer::printed`].
    Printed(usize),
}

pub(super) trait AsChild: Copy {
    fn child(self) -> Child;
}

impl AsChild for TemplateNodeIdentifier {
    fn child(self) -> Child {
        Child::Node(self)
    }
}

impl AsChild for Child {
    fn child(self) -> Child {
        self
    }
}

impl<'x> Printer<'_, '_, 'x> {
    /// Whether the plugin's `print` for the root `Fragment` gives its empty result.
    pub(super) fn is_empty_fragment(&self, children: &[Child]) -> bool {
        children.is_empty() || children.iter().all(|&c| self.child_is_empty_text(c))
    }

    /// `print` for the root `Fragment`, which is not empty.
    pub(super) fn fragment(&mut self, children: &[Child]) -> R<()> {
        self.trim_children(children);
        write::open(&mut self.out, Container::Group);
        let start = self.out.elements().len();
        self.print_children(children)?;
        // Trimmed at their ends already, the children start with text, so only their end is left.
        trim_end(&mut self.out, start);
        write::hardline(&mut self.out);
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    /// `trimChildren`.
    fn trim_children(&mut self, children: &[Child]) {
        let first = children
            .iter()
            .position(|&c| !self.child_is_empty_text(c))
            .unwrap_or(children.len() - 1);
        let last = children
            .iter()
            .rposition(|&c| !self.child_is_empty_text(c))
            .unwrap_or(0);
        for &c in &children[..=first] {
            if let Some(t) = self.child_text(c) {
                self.trim_left(t);
            }
        }
        for &c in children[last..].iter().rev() {
            if let Some(t) = self.child_text(c) {
                self.trim_right(t);
            }
        }
    }

    /// The text node `c` is, if it is one.
    pub(super) fn child_text(&self, c: impl AsChild) -> Option<TemplateNodeIdentifier> {
        match c.child() {
            Child::Node(n) if self.is_text(n) => Some(n),
            _ => None,
        }
    }

    fn child_is_empty_text(&self, c: impl AsChild) -> bool {
        self.child_text(c).is_some_and(|t| self.is_empty_text(t))
    }

    fn child_is_block(&self, c: impl AsChild) -> bool {
        matches!(c.child(), Child::Node(n) if self.is_block(n))
    }

    fn child_is_inline(&self, c: impl AsChild) -> bool {
        matches!(c.child(), Child::Node(n) if self.is_inline(n))
    }

    fn print_child(&mut self, c: impl AsChild) -> R<()> {
        match c.child() {
            Child::Node(n) => self.node(n),
            Child::Printed(i) => {
                self.out.write_element(self.printed[i].clone());
                Ok(())
            }
        }
    }

    /// `printChildren`, after which a `prettier-ignore` comment that ends the list ignores
    /// nothing.
    pub(super) fn print_children<C: AsChild>(&mut self, children: &[C]) -> R<()> {
        let printed = self.print_list(children);
        // The plugin's flag reaches whatever it prints next, which keeps unrelated code as written.
        self.ignore.next = false;
        printed
    }

    /// A list of several children that holds a block ends by breaking its parent.
    fn print_list<C: AsChild>(&mut self, children: &[C]) -> R<()> {
        // `printChildren` prints each node as it is inside `<pre>`.
        if self.in_pre {
            for &c in children {
                self.print_child(c)?;
            }
            return Ok(());
        }
        // `prepareChildren`: text emptied by earlier trims is gone.
        let is_gone = |p: &Self, c: C| p.child_text(c).is_some_and(|t| p.raw(t).is_empty());
        let prepared: Cow<'_, [C]> = if children.iter().any(|&c| is_gone(self, c)) {
            Cow::Owned(
                children
                    .iter()
                    .copied()
                    .filter(|&c| !is_gone(self, c))
                    .collect(),
            )
        } else {
            Cow::Borrowed(children)
        };
        if prepared.is_empty() {
            return Ok(());
        }
        let mut ws_of_prev_text = false;
        // The inline child before is in a group the line this text starts with closes.
        let mut grouped = false;
        let n = prepared.len();
        for i in 0..n {
            let child = prepared[i];
            if let Some(text) = self.child_text(child) {
                ws_of_prev_text = false;
                if i == 0 || i == n - 1 {
                    self.node(text)?;
                    continue;
                }
                let prev = prepared[i - 1];
                let next = prepared[i + 1];
                if std::mem::take(&mut grouped) {
                    self.trim_left(text);
                    write::line(&mut self.out);
                    write::close(&mut self.out, Container::Group);
                } else if self.child_is_block(prev) && self.starts_with_space(text) {
                    self.trim_left(text);
                }
                if self.text_ends_ws(text) {
                    if self.child_is_inline(next) && !self.text_ends_linebreak(text, 1) {
                        ws_of_prev_text = !self.child_is_block(prev);
                        self.trim_right(text);
                    }
                    if self.child_is_block(next) && !self.text_ends_linebreak(text, 2) {
                        ws_of_prev_text = !self.child_is_block(prev);
                        self.trim_right(text);
                    }
                }
                self.node(text)?;
            } else if self.child_is_block(child) {
                let prev = i.checked_sub(1).map(|j| prepared[j]);
                if let Some(p) = prev
                    && !self.child_is_block(p)
                    && self
                        .child_text(p)
                        .is_none_or(|t| ws_of_prev_text || !self.text_ends_ws(t))
                {
                    write::softline(&mut self.out);
                }
                self.print_child(child)?;
                if let Some(&next) = prepared.get(i + 1) {
                    let followed_by_inline = prepared
                        .get(i + 2)
                        .is_some_and(|&x| self.child_is_inline(x));
                    if self.child_text(next).is_none_or(|t| {
                        (!self.is_empty_text(t) || followed_by_inline)
                            && !self.text_starts_linebreak(t)
                    }) {
                        write::softline(&mut self.out);
                    }
                }
                ws_of_prev_text = false;
            } else if self.child_is_inline(child) {
                // `group([child, line])`, for the space the next text starts with.
                grouped = i + 2 < n
                    && (self.child_text(prepared[i + 1]))
                        .is_some_and(|t| self.starts_with_space(t));
                if grouped {
                    write::open(&mut self.out, Container::Group);
                }
                if ws_of_prev_text {
                    write::open(&mut self.out, Container::Group);
                    write::line(&mut self.out);
                    self.print_child(child)?;
                    write::close(&mut self.out, Container::Group);
                } else {
                    self.print_child(child)?;
                }
                ws_of_prev_text = false;
            } else {
                self.print_child(child)?;
                ws_of_prev_text = false;
            }
        }
        if n > 1 && prepared.iter().any(|&c| self.child_is_block(c)) {
            write::break_parent(&mut self.out);
        }
        Ok(())
    }

    /// Text that starts with whitespace on the line of the child before it.
    fn starts_with_space(&self, text: TemplateNodeIdentifier) -> bool {
        self.text_starts_ws(text) && !self.is_empty_text(text) && !self.text_starts_linebreak(text)
    }

    /// The plugin's test at the top of `print`: whether a `prettier-ignore` comment or range keeps
    /// the node as written, which consumes the comment.
    fn keeps_source(&mut self, identifier: TemplateNodeIdentifier) -> bool {
        let range_end = || match *self.c.node(identifier) {
            TemplateNode::Comment { data, .. } => {
                data.text(self.source_text)
                    .trim_matches(is_ecmascript_whitespace)
                    == "prettier-ignore-end"
            }
            _ => false,
        };
        // The plugin embeds a `<script>` or `<style>` element, which `print` never sees.
        if !(self.ignore.next || (self.ignore.range && !range_end()))
            || self.is_empty_text(identifier)
            || matches!(self.element_name(identifier), Some("script" | "style"))
        {
            return false;
        }
        self.ignore.next = false;
        true
    }

    /// The node's source, each line after the first on a literal line, as the plugin slices it
    /// from the text Prettier read with `\n` line endings.
    fn as_written(&mut self, identifier: TemplateNodeIdentifier) {
        let span = self.c.node(identifier).span();
        // The JavaScript comments inside are printed with the rest of the source.
        self.embedder.kept.push(span);
        literal_lines(&mut self.out, span.text(self.source_text));
    }

    /// The plugin's `isNodeTopLevelHTML`: the node is a child of the root.
    fn is_root_child(&self, identifier: TemplateNodeIdentifier) -> bool {
        let c = self.c;
        let start = c.node(identifier).span().start_offset;
        let root = c.children(c.root);
        root.binary_search_by_key(&start, |&n| c.node(n).span().start_offset)
            .is_ok_and(|i| root[i] == identifier)
    }

    /// `print` for one template node.
    pub(super) fn node(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        if self.keeps_source(identifier) {
            self.as_written(identifier);
            return Ok(());
        }
        match *self.c.node(identifier) {
            TemplateNode::Text { .. } => {
                self.text_node(identifier);
                Ok(())
            }
            TemplateNode::Comment { data, .. } => {
                let source_text = self.source_text;
                let data = data.text(source_text);
                match data.trim_matches(is_ecmascript_whitespace) {
                    "prettier-ignore-start" if self.is_root_child(identifier) => {
                        self.ignore.range = true;
                    }
                    "prettier-ignore-end" if self.is_root_child(identifier) => {
                        self.ignore.range = false;
                    }
                    "prettier-ignore" => self.ignore.next = true,
                    _ => {}
                }
                write::open(&mut self.out, Container::Group);
                write::lit(&mut self.out, "<!--");
                write::text(&mut self.out, data);
                write::lit(&mut self.out, "-->");
                write::close(&mut self.out, Container::Group);
                Ok(())
            }
            TemplateNode::Expression { expression, .. } => {
                let e = self.markup_expression(expression)?;
                self.between("{", e, "}");
                Ok(())
            }
            TemplateNode::Element { .. } => self.element(identifier),
            TemplateNode::If { .. } => self.if_block(identifier),
            TemplateNode::Each { .. } => self.each_block(identifier),
            TemplateNode::Key { .. } => self.key_block(identifier),
            TemplateNode::Await { .. } => self.await_block(identifier),
            TemplateNode::Snippet { .. } => self.snippet_block(identifier),
            TemplateNode::Html { expression, .. } => self.tag("{@html ", expression),
            TemplateNode::Render { expression, .. } => self.tag("{@render ", expression),
            TemplateNode::Const { declaration, span } => {
                self.refuse_unembedded(span)?;
                let d = self.const_tag(declaration)?;
                self.between("{@const ", d, "}");
                Ok(())
            }
            TemplateNode::Declaration { declaration, span } => {
                self.refuse_unembedded(span)?;
                let d = self.template_statement(declaration)?;
                self.between("{", d, "}");
                Ok(())
            }
            TemplateNode::Debug {
                identifiers, span, ..
            } => {
                // The plugin prints the names only and deletes the comments.
                let comments = (self.c.tokens.within(span).iter())
                    .filter(|t| t.kind == TokenType::JavaScriptComment)
                    .map(|t| (t.span, "a comment in {@debug}, which the plugin deletes"));
                self.embedder.dropped.extend(comments);
                let javascript = &self.c.javascript;
                let names: Vec<&str> = self
                    .c
                    .debug_identifiers(identifiers)
                    .iter()
                    .filter_map(|&n| match javascript.get_expression(n) {
                        Expression::Identifier(identifier) => Some(identifier.name.as_str()),
                        _ => None,
                    })
                    .collect();
                let text = if names.is_empty() {
                    "{@debug}".to_owned()
                } else {
                    format!("{{@debug {}}}", names.join(", "))
                };
                write::text(&mut self.out, &text);
                Ok(())
            }
        }
    }

    /// `e` between two literal texts.
    fn between(&mut self, open: &'static str, e: FormatElement<'x>, close: &'static str) {
        write::lit(&mut self.out, open);
        self.out.write_element(e);
        write::lit(&mut self.out, close);
    }

    pub(super) fn text_node(&mut self, identifier: TemplateNodeIdentifier) {
        // Rewritten text is moved out and back, so printing it never copies it.
        let stored = self.text[identifier as usize].take();
        let raw: &str = match &stored {
            Some(t) => t,
            None => self.source_text_of(identifier),
        };
        if self.in_pre {
            write::text(&mut self.out, raw);
        } else {
            self.whitespace_or_words(raw);
        }
        self.text[identifier as usize] = stored;
    }

    /// Text outside `<pre>`: `printWhitespace` when it is only whitespace, else its words in a
    /// fill.
    pub(super) fn whitespace_or_words(&mut self, raw: &str) {
        if only_ws(raw) {
            self.whitespace(raw);
        } else {
            self.split_text(raw);
        }
    }

    /// `printWhitespace`.
    fn whitespace(&mut self, text: &str) {
        let newlines = text.matches('\n').count();
        if newlines >= 2 {
            write::hardline(&mut self.out);
            write::hardline(&mut self.out);
        } else if newlines == 1 {
            write::hardline(&mut self.out);
        } else if !text.is_empty() {
            write::line(&mut self.out);
        }
    }

    /// `splitTextToDocs` in a fill, for text with a word: the words joined by lines, and the
    /// whitespace at either end a line, or hard lines when it holds line breaks.
    fn split_text(&mut self, text: &str) {
        let f = &mut self.out;
        write::open(f, Container::Fill);
        if text.starts_with(is_collapse_ws) {
            if starts_with_linebreak(text, 2) {
                entry(f, write::hardline);
                entry(f, write::hardline);
            } else if starts_with_linebreak(text, 1) {
                entry(f, write::hardline);
            } else {
                entry(f, write::line);
            }
        }
        // A run of whitespace splits into empty words, which the lines between words collapse.
        for (i, w) in text
            .split(is_collapse_ws)
            .filter(|w| !w.is_empty())
            .enumerate()
        {
            if i > 0 {
                entry(f, write::line);
            }
            write::open(f, Container::Entry);
            write::text(f, w);
            write::close(f, Container::Entry);
        }
        if text.ends_with(is_collapse_ws) {
            if ends_with_linebreak(text, 1) {
                entry(f, write::hardline);
            } else {
                entry(f, write::line);
            }
            if ends_with_linebreak(text, 2) {
                entry(f, write::hardline);
            }
        }
        write::close(f, Container::Fill);
    }
}

/// A fill's entry of one line.
fn entry(
    f: &mut Formatter<'_, '_, DocumentContext>,
    line: fn(&mut Formatter<'_, '_, DocumentContext>),
) {
    write::open(f, Container::Entry);
    line(f);
    write::close(f, Container::Entry);
}

/// The root's `trimRight` over what `f` wrote from `start` on: it drops the lines, break parents
/// and spaces that end the document, and goes into the last group or fill only while it dropped
/// nothing but soft lines and empty containers, which the plugin counts as empty documents.
fn trim_end<C>(f: &mut Formatter<'_, '_, C>, start: usize) {
    use oxc_formatter_core::tag::Tag;
    // Where the level being trimmed ends; the closing tags after it stay.
    let mut end = f.elements().len();
    loop {
        let elements = f.elements();
        let mut kept = end;
        let mut only_empty = true;
        while kept > start {
            match &elements[kept - 1] {
                FormatElement::Line(mode) if !mode.will_break() => {}
                FormatElement::Line(_) | FormatElement::ExpandParent | FormatElement::Space => {
                    only_empty = false;
                }
                FormatElement::Text { text, .. } if only_ws(text) => only_empty = false,
                FormatElement::Token { text } if only_ws(text) => only_empty = false,
                _ => break,
            }
            kept -= 1;
        }
        if kept < end {
            let closing = elements[end..].to_vec();
            f.replace_end(kept, &closing);
            end = kept;
            if !only_empty {
                return;
            }
            continue;
        }
        match elements[..end].last() {
            Some(FormatElement::Tag(Tag::EndGroup | Tag::EndFill | Tag::EndEntry)) => end -= 1,
            // A container left empty is an empty document too, dropped with its closing tag.
            Some(FormatElement::Tag(Tag::StartGroup(_) | Tag::StartFill | Tag::StartEntry))
                if end > start && end < elements.len() =>
            {
                let closing = elements[end + 1..].to_vec();
                f.replace_end(end - 1, &closing);
                end -= 1;
            }
            _ => return,
        }
    }
}
