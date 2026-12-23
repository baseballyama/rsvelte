use oxc_formatter_core::FormatElement;
use rsvelte_document_printer::write::{self, Container};
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;

use super::children::Child;
use super::whitespace::only_ws;
use super::{
    Attribute, AttributeKind, AttributeValue, Component, Cow, ElementKind, Line, Part, Printer, R,
    ScriptParser, Span, TagAttributes, TemplateNode, TemplateNodeIdentifier, Unsupported,
    literal_lines, script_parser,
};
use crate::options::Part as SortPart;

impl<'x> Printer<'_, '_, 'x> {
    /// `printTopLevelParts`: options, scripts, markup and styles in `svelteSortOrder`, or in the
    /// source's order without one.
    pub(super) fn top_level(&mut self) -> R<()> {
        self.refuse_moved_comments()?;
        let c = self.c;
        for span in hoisted(c) {
            self.refuse_unembedded(span)?;
        }
        let mut root = c.children(c.root).to_vec();
        // Each `<script>` and `<style>`, whose tag is the same index of `self.printed`.
        let mut hoisted = Vec::new();
        for script in c.scripts() {
            let comments = self.leading_comments(&mut root, script.span.start_offset);
            let body = if self.ignores(&comments)
                || self.unsupported(&script.attributes)
                || self.readings.kept.contains(&script.content)
            {
                self.preformatted(script.content)
            } else {
                self.refuse_script_language(&script.attributes, script.content, true)?;
                if script_parser(&script.attributes, self.source_text) == ScriptParser::Json {
                    self.json_body(script.content)
                } else {
                    // The plugin's parser reads the script as TypeScript, so the component's
                    // program serves only where it was read as TypeScript too.
                    let program = (self.c.javascript.get_program(script.program).source_type)
                        .is_typescript()
                        .then_some(script.program)
                        .filter(|_| !self.readings.jsx.contains(&script.content));
                    self.script_body(script.content, program)?
                }
            };
            self.root_tag("script", &comments, &script.attributes, body)?;
            hoisted.push((SortPart::Scripts, script.span));
        }
        if let Some(style) = &c.style {
            let comments = self.leading_comments(&mut root, style.span.start_offset);
            // The plugin takes the body out before Svelte parses, so Svelte's CSS errors do not
            // reach it.
            let body = if self.ignores(&comments) || self.unsupported(&style.attributes) {
                self.preformatted(style.content)
            } else {
                self.style_body(style.content, &style.attributes)?
            };
            self.root_tag("style", &comments, &style.attributes, body)?;
            hoisted.push((SortPart::Styles, style.span));
        }
        // `insertPragma`: `<!-- @format -->` on a line of its own above the rest.
        let pragma = self.options.insert_pragma && !super::has_pragma(self.source_text);
        if pragma {
            write::lit(&mut self.out, "<!-- @format -->");
            write::hardline(&mut self.out);
        }
        let Some(order) = self.options.svelte_sort_order.0 else {
            return self.in_source_order(&root, &hoisted);
        };
        let (options, root) = self.svelte_options(root)?;
        let root: Vec<Child> = root.into_iter().map(Child::Node).collect();
        let root = self.merged_root(&root);
        write::open(&mut self.out, Container::Group);
        // The plugin joins the parts with hard lines, and only groups them under a pragma.
        let mut first = true;
        let mut separate = |p: &mut Self| {
            if !pragma && !std::mem::take(&mut first) {
                write::hardline(&mut p.out);
            }
        };
        for part in order {
            match part {
                SortPart::Options => {
                    if let Some(options) = &options {
                        separate(self);
                        self.out.write_element(options.clone());
                    }
                }
                SortPart::Markup => {
                    if !self.is_empty_fragment(&root) {
                        separate(self);
                        self.fragment(&root)?;
                    }
                }
                SortPart::Scripts | SortPart::Styles => {
                    for (h, _) in hoisted.iter().enumerate().filter(|(_, h)| h.0 == part) {
                        separate(self);
                        self.out.write_element(self.printed[h].clone());
                        write::hardline(&mut self.out);
                    }
                }
            }
        }
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    /// A root `<script>` or `<style>` under the comments moved above it, printed ahead of the
    /// markup it is placed in.
    fn root_tag(
        &mut self,
        tag: &'static str,
        comments: &[(Span, bool)],
        attributes: &[TagAttributes],
        body: FormatElement<'x>,
    ) -> R<()> {
        let printed = self.captured(|p| {
            p.with_comments(comments);
            let attributes = |p: &mut Self| {
                p.tag_attributes(attributes);
                Ok(())
            };
            p.embed_tag(tag, attributes, body)
        })?;
        self.printed.push(printed);
        Ok(())
    }

    /// `svelteSortOrder: "none"`: each `<script>` and `<style>` goes back before the root node that
    /// starts where it ends, or after the last node if that ends where it starts. The plugin
    /// drops a part that finds no such place and repeats one that finds two, so those are refused.
    fn in_source_order(
        &mut self,
        root: &[TemplateNodeIdentifier],
        hoisted: &[(SortPart, Span)],
    ) -> R<()> {
        let c = self.c;
        let end = self.source_text.len() as u32;
        // The plugin parses the trimmed source, where whitespace alone at either end is no node.
        let mut children: Vec<(Child, Span)> = root
            .iter()
            .filter(|&&n| {
                let span = c.node(n).span();
                !(self.is_text(n)
                    && (span.start_offset == 0 || span.end_offset == end)
                    && self
                        .raw(n)
                        .trim_matches(is_ecmascript_whitespace)
                        .is_empty())
            })
            .map(|&n| (Child::Node(n), c.node(n).span()))
            .collect();
        let mut by_end = vec![true; hoisted.len()];
        let mut placed = vec![0_u32; hoisted.len()];
        let mut i = 0;
        while i < children.len() {
            let span = children[i].1;
            if let Some(h) = (0..hoisted.len())
                .find(|&h| by_end[h] && hoisted[h].1.end_offset == span.start_offset)
            {
                by_end[h] = false;
                placed[h] += 1;
                children.insert(i, (Child::Printed(h), hoisted[h].1));
            } else if i + 1 == children.len()
                && let Some(h) =
                    (0..hoisted.len()).find(|&h| hoisted[h].1.start_offset == span.end_offset)
            {
                placed[h] += 1;
                children.push((Child::Printed(h), hoisted[h].1));
            }
            i += 1;
        }
        if let Some(h) = placed.iter().position(|&n| n != 1) {
            return Err(Unsupported::at(
                "a <script> or <style> that `svelteSortOrder: none` drops or repeats",
                hoisted[h].1,
            ));
        }
        let children: Vec<Child> = children.into_iter().map(|(c, _)| c).collect();
        let root = self.merged_root(&children);
        if self.is_empty_fragment(&root) {
            return Ok(());
        }
        self.fragment(&root)
    }

    /// `<svelte:options …/>`, as the plugin prints it at the top or, unsorted, in place.
    pub(super) fn options_tag(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let c = self.c;
        let TemplateNode::Element { attributes, .. } = *c.node(identifier) else {
            unreachable!("an element")
        };
        let attributes = attributes.get(&c.attributes);
        let same_line = self.options.bracket_same_line;
        write::open(&mut self.out, Container::Group);
        write::lit(&mut self.out, "<svelte:options");
        write::open(&mut self.out, Container::Indent);
        write::open(&mut self.out, Container::Group);
        let attribute_line = self.attribute_line(attributes.len() > 1);
        for a in attributes {
            attribute_line(&mut self.out);
            self.attribute(a, ElementKind::Other)?;
        }
        if !same_line {
            write::open(&mut self.out, Container::Dedent);
            write::line(&mut self.out);
            write::close(&mut self.out, Container::Dedent);
        }
        write::close(&mut self.out, Container::Group);
        write::close(&mut self.out, Container::Indent);
        write::lit(&mut self.out, if same_line { " />" } else { "/>" });
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    /// `printSvelteOptions` with `stripSvelteOptionsComment`: Svelte takes `<svelte:options>` out
    /// of the root, and the plugin moves the comment right above it along. Returns its layout and
    /// the root's children without them.
    fn svelte_options(
        &mut self,
        mut root: Vec<TemplateNodeIdentifier>,
    ) -> R<(Option<FormatElement<'x>>, Vec<TemplateNodeIdentifier>)> {
        let c = self.c;
        let Some(at) = root
            .iter()
            .position(|&n| self.element_name(n) == Some("svelte:options"))
        else {
            return Ok((None, root));
        };
        let identifier = root.remove(at);
        let span = c.node(identifier).span();
        let mut comment = None;
        for i in 0..root.len() {
            let TemplateNode::Comment { span: s, .. } = *c.node(root[i]) else {
                continue;
            };
            if s.end_offset == span.start_offset {
                comment = Some(root.remove(i));
                break;
            }
            if root.get(i + 1).is_some_and(|&n| {
                self.is_text(n)
                    && only_ws(self.raw(n))
                    && c.node(n).span().end_offset == span.start_offset
            }) {
                comment = Some(root.remove(i));
                root.remove(i);
                break;
            }
        }
        let options = self.captured(|p| {
            if let Some(comment) = comment {
                write::open(&mut p.out, Container::Group);
                p.node(comment)?;
                write::hardline(&mut p.out);
            }
            write::open(&mut p.out, Container::Group);
            p.options_tag(identifier)?;
            write::hardline(&mut p.out);
            write::close(&mut p.out, Container::Group);
            if comment.is_some() {
                write::close(&mut p.out, Container::Group);
            }
            Ok(())
        })?;
        Ok((Some(options), root))
    }

    /// `removeAndGetLeadingComments`: the comments right above the root part that starts at
    /// `start`, in source order, each with whether an empty line follows it. They and the
    /// whitespace after each leave `root`; the whitespace above the first stays.
    fn leading_comments(
        &self,
        root: &mut Vec<TemplateNodeIdentifier>,
        start: u32,
    ) -> Vec<(Span, bool)> {
        let c = self.c;
        let mut comments = Vec::new();
        let mut after: Vec<Option<TemplateNodeIdentifier>> = Vec::new();
        let mut at = start;
        while let Some(&previous) = root.iter().find(|&&n| c.node(n).span().end_offset == at) {
            if let TemplateNode::Comment { data, .. } = *c.node(previous)
                && !matches!(
                    data.text(self.source_text)
                        .trim_matches(is_ecmascript_whitespace),
                    "prettier-ignore-start" | "prettier-ignore-end"
                )
            {
                comments.push((previous, data));
                if comments.len() != after.len() {
                    after.push(None);
                }
            } else if self.is_text(previous) && only_ws(self.raw(previous)) {
                after.push(Some(previous));
            } else {
                break;
            }
            at = c.node(previous).span().start_offset;
        }
        after.truncate(comments.len());
        root.retain(|n| {
            !comments.iter().any(|&(comment, _)| comment == *n) && !after.contains(&Some(*n))
        });
        comments
            .iter()
            .zip(&after)
            .rev()
            .map(|(&(_, data), text)| {
                let empty_line = text.is_some_and(|t| self.raw(t).split('\n').count() > 2);
                (data, empty_line)
            })
            .collect()
    }

    /// `embedTag` keeps the body as it is when the comment right above is `prettier-ignore`.
    fn ignores(&self, comments: &[(Span, bool)]) -> bool {
        comments.last().is_some_and(|&(data, _)| {
            data.text(self.source_text)
                .trim_matches(is_ecmascript_whitespace)
                == "prettier-ignore"
        })
    }

    /// `preformattedBody`: the text without its first and last line break, on a literal line.
    fn preformatted(&mut self, content: Span) -> FormatElement<'x> {
        self.embedder.kept.push(content);
        let text = content.text(self.source_text);
        if text.is_empty() {
            return write::layout(&mut self.out, |_| {});
        }
        let blank = |c: char| matches!(c, '\t' | '\x0C' | '\r' | ' ');
        let start = text
            .find(|c: char| !blank(c))
            .filter(|&i| text[i..].starts_with('\n'))
            .map_or(0, |i| i + 1);
        let text = &text[start..];
        let end = text
            .rfind(|c: char| !blank(c))
            .filter(|&i| text[i..].starts_with('\n'))
            .unwrap_or(text.len());
        write::layout(&mut self.out, |f| {
            write::literalline(f);
            literal_lines(f, &text[..end]);
            write::hardline(f);
        })
    }

    /// `embedTag`'s moved comments, each on its own line above the tag.
    fn with_comments(&mut self, comments: &[(Span, bool)]) {
        let source_text = self.source_text;
        for &(data, empty_line) in comments {
            write::text_parts(&mut self.out, ["<!--", data.text(source_text), "-->"]);
            write::hardline(&mut self.out);
            if empty_line {
                write::hardline(&mut self.out);
            }
        }
    }

    /// The plugin keeps `<!-- #endregion -->` below a `<script>`/`<style>`; that is not ported.
    pub(super) fn refuse_moved_comments(&self) -> R<()> {
        let c = self.c;
        let options: Vec<Span> = (c.children(c.root).iter())
            .filter(|&&n| self.element_name(n) == Some("svelte:options"))
            .map(|&n| c.node(n).span())
            .collect();
        for &identifier in c.children(c.root) {
            let TemplateNode::Comment { span, data } = *c.node(identifier) else {
                continue;
            };
            let follows = |tag: &Span| {
                let between = tag.end_offset as usize..span.start_offset as usize;
                tag.end_offset <= span.start_offset && only_ws(&self.source_text[between])
            };
            let message = if hoisted(c).any(|tag| follows(&tag)) {
                "`<!-- #endregion -->` after <script> or <style>"
            } else if options.iter().any(follows) {
                "`<!-- #endregion -->` after <svelte:options>"
            } else {
                continue;
            };
            if data
                .text(self.source_text)
                .to_ascii_lowercase()
                .contains("endregion")
            {
                return Err(Unsupported::at(message, span));
            }
        }
        Ok(())
    }

    /// `mergeAdjacentTextNodesInFragment` on the root, where removing `<script>` and `<style>`
    /// leaves text nodes side by side, after the plugin's `text.trim()` of the whole source.
    pub(super) fn merged_root(&mut self, root: &[Child]) -> Vec<Child> {
        let mut out: Vec<Child> = Vec::new();
        let c = self.c;
        // Only text at the source's own ends: a hoisted `<script>` or `<style>` may stand
        // between the first or last root child and the end.
        if let Some(first) = root
            .first()
            .and_then(|&f| self.child_text(f))
            .filter(|&f| c.node(f).span().start_offset == 0)
        {
            let t = self.raw(first).trim_start_matches(is_ecmascript_whitespace);
            self.set_raw(first, Cow::Owned(t.to_owned()));
        }
        let end = self.source_text.len();
        if let Some(last) = root
            .last()
            .and_then(|&l| self.child_text(l))
            .filter(|&l| c.node(l).span().end_offset as usize == end)
        {
            let t = self.raw(last).trim_end_matches(is_ecmascript_whitespace);
            self.set_raw(last, Cow::Owned(t.to_owned()));
        }
        for &child in root {
            if let Some(prev) = out.last().and_then(|&p| self.child_text(p))
                && let Some(text) = self.child_text(child)
            {
                self.trim_right(prev);
                let merged = format!("{}{}", self.raw(prev), self.raw(text));
                self.set_raw(prev, Cow::Owned(merged));
                continue;
            }
            out.push(child);
        }
        out
    }

    /// A root `<script>` / `<style>`'s attributes, each after its attribute line.
    fn tag_attributes(&mut self, attributes: &[TagAttributes]) {
        let source_text = self.source_text;
        let attribute_line = self.attribute_line(attributes.len() > 1);
        for &(name, value) in attributes {
            attribute_line(&mut self.out);
            write::text(&mut self.out, name.text(source_text));
            if let Some(v) = value {
                write::lit(&mut self.out, "=\"");
                let value = super::attributes::in_double_quotes(v.text(source_text));
                literal_lines(&mut self.out, &value);
                write::lit(&mut self.out, "\"");
            }
        }
    }

    /// `embedTag`: the tag with the `attributes` it writes, each after its attribute line, and
    /// `body`.
    pub(super) fn embed_tag(
        &mut self,
        tag: &'static str,
        attributes: impl FnOnce(&mut Self) -> R<()>,
        body: FormatElement<'x>,
    ) -> R<()> {
        write::open(&mut self.out, Container::Group);
        write::open(&mut self.out, Container::Group);
        write::lit(&mut self.out, "<");
        write::lit(&mut self.out, tag);
        write::open(&mut self.out, Container::Indent);
        write::open(&mut self.out, Container::Group);
        attributes(self)?;
        if !self.options.bracket_same_line {
            write::open(&mut self.out, Container::Dedent);
            write::softline(&mut self.out);
            write::close(&mut self.out, Container::Dedent);
        }
        write::close(&mut self.out, Container::Group);
        write::close(&mut self.out, Container::Indent);
        write::lit(&mut self.out, ">");
        write::close(&mut self.out, Container::Group);
        self.out.write_element(body);
        write::text_parts(&mut self.out, ["</", tag, ">"]);
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    /// `[indent([hardline, body]), hardline]`, without the `indent` when
    /// `svelteIndentScriptAndStyle` is off. The plugin trims the body's trailing lines, which
    /// [`rsvelte_document_printer::Embedding::kept`] has stripped from its layout.
    pub(super) fn indented_body(&mut self, body: FormatElement<'x>) -> FormatElement<'x> {
        let indent = self.options.svelte_indent_script_and_style;
        write::layout(&mut self.out, |f| {
            if indent {
                write::open(f, Container::Indent);
            }
            write::hardline(f);
            f.write_element(body);
            if indent {
                write::close(f, Container::Indent);
            }
            write::hardline(f);
        })
    }

    /// `getAttributeLine`: each attribute on its own line under `singleAttributePerLine`, when
    /// there is more than one.
    pub(super) fn attribute_line(&self, many: bool) -> Line {
        if self.options.single_attribute_per_line && many {
            write::hardline
        } else {
            write::line
        }
    }
}

mod language;
mod nested;

/// The `<script>` and `<style>` tags the plugin prints apart from the markup.
fn hoisted(c: &Component) -> impl Iterator<Item = Span> + '_ {
    let scripts = c.scripts().map(|s| s.span);
    scripts.chain(c.style.iter().map(|s| s.span))
}
