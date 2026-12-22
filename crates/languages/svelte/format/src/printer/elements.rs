use oxc_formatter_core::Formatter;
use rsvelte_document_printer::DocumentContext;
use rsvelte_document_printer::write::{self, Container};
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;

use super::expressions::Comments;
use super::whitespace::is_collapse_ws;
use super::{
    Attribute, AttributeKind, AttributeValue, ElementKind, LayoutInstructionIdentifier, Part,
    Printer, R, TemplateNode, TemplateNodeIdentifier, TokenType, Unsupported,
};
use crate::options::WhitespaceSensitivity;

mod comments;

/// One of Prettier's lines, or nothing, where a separator goes.
type Line = fn(&mut Formatter<'_, '_, DocumentContext>);

const fn nothing(_: &mut Formatter<'_, '_, DocumentContext>) {}

impl Printer<'_, '_, '_> {
    #[expect(
        clippy::too_many_lines,
        reason = "ports the plugin's element branch of `print` in one piece"
    )]
    pub(super) fn element(&mut self, identifier: TemplateNodeIdentifier) -> R<()> {
        let TemplateNode::Element {
            name,
            attributes,
            self_closing: did_self_close,
            regular,
            ..
        } = *self.c.node(identifier)
        else {
            unreachable!("an element")
        };
        let name = name.text(self.source_text);
        // Only `svelteSortOrder: "none"` leaves it among the root's children.
        if name == "svelte:options" {
            return self.options_tag(identifier).map(|d| self.put(d));
        }
        match name {
            "script" => return self.nested_tag(identifier, "script").map(|d| self.put(d)),
            "style" => return self.nested_tag(identifier, "style").map(|d| self.put(d)),
            _ => {}
        }
        if name == "template" && self.is_pug(attributes.get(&self.c.attributes)) {
            return self.nested_tag(identifier, "template").map(|d| self.put(d));
        }
        let children = self.children(identifier);
        let is_empty = children.iter().all(|&c| self.is_empty_text(c));
        let kind = if regular {
            ElementKind::Regular
        } else {
            ElementKind::Other
        };
        let is_doctype = name.eq_ignore_ascii_case("!DOCTYPE");
        let self_closing = is_empty
            && (did_self_close
                || rsvelte_markup_syntax::is_void(name)
                || is_doctype
                || name == "svelte:window");
        let was_pre = self.in_pre;
        let is_pre_el = kind == ElementKind::Regular
            && matches!(name.to_ascii_lowercase().as_str(), "pre" | "textarea");
        let in_pre = was_pre || is_pre_el;
        let hug_start = self.should_hug(identifier, children, true, in_pre);
        let hug_end = self.should_hug(identifier, children, false, in_pre);

        let mut attribute_docs = Vec::new();
        let c = self.c;
        let attributes = attributes.get(&c.attributes);
        // Svelte takes `this` out of the attributes, and the plugin prints it first.
        let this = matches!(name, "svelte:component" | "svelte:element")
            .then(|| {
                attributes.iter().position(|a| {
                    a.kind == AttributeKind::Attribute && a.name.text(self.source_text) == "this"
                })
            })
            .flatten();
        let many = attributes.len() - usize::from(this.is_some()) > 1
            || (this.is_some() && attributes.len() > 1);
        if let Some(i) = this {
            let line = self.attribute_line(many);
            let document = self.this_binding(&attributes[i], name == "svelte:element")?;
            attribute_docs.push(self.cat(&[line, document]));
        }
        let tag = self.c.node(identifier).span();
        // Most tags hold no comment, and their attributes print without the search.
        let comments = self.holds_comment(tag).then(|| {
            let listed: Vec<&Attribute> = (attributes.iter().enumerate())
                .filter(|&(i, _)| Some(i) != this)
                .map(|(_, a)| a)
                .collect();
            let after_name = this.map_or(tag.start_offset, |i| attributes[i].span.end_offset);
            let (comments, dangling) =
                self.attribute_comments(tag.start_offset, after_name, &listed);
            // Where the attributes' group ends in a line break.
            let ends_line = !self.options.bracket_same_line
                && if self_closing {
                    !is_doctype
                } else {
                    (is_empty || !hug_start) && !in_pre
                };
            (comments, ends_line, dangling)
        });
        // The plugin's `isPreTagContent` counts the `<pre>` itself, attributes included.
        self.in_pre = in_pre;
        let listed = (attributes.iter().enumerate()).filter(|&(i, _)| Some(i) != this);
        for (j, (_, a)) in listed.enumerate() {
            let line = self.attribute_line(many);
            let document = self.attribute(a, kind).and_then(|d| match &comments {
                Some((comments, ends_line, _)) => self.commented(&comments[j], d, *ends_line),
                None => Ok(d),
            });
            let document = match document {
                Ok(d) => d,
                Err(e) => {
                    self.in_pre = was_pre;
                    return Err(e);
                }
            };
            attribute_docs.push(self.cat(&[line, document]));
        }
        self.in_pre = was_pre;
        let trailing_line_comment = match &comments {
            Some((_, _, dangling)) => self.dangling_comments(dangling, &mut attribute_docs),
            None => false,
        };
        let last_in_block = self
            .is_block(identifier)
            .then(|| {
                children
                    .iter()
                    .rev()
                    .copied()
                    .find(|&c| !self.is_empty_text(c))
            })
            .flatten();
        let same_line = self.options.bracket_same_line;
        let has_attributes = !attribute_docs.is_empty();
        write::open(&mut self.out, Container::Group);
        write::lit(&mut self.out, "<");
        write::text(&mut self.out, name);
        write::open(&mut self.out, Container::Indent);
        write::open(&mut self.out, Container::Group);
        for d in attribute_docs {
            self.put(d);
        }
        if self_closing {
            if !same_line && !is_doctype && !trailing_line_comment {
                self.dedented(write::line);
            }
            write::close(&mut self.out, Container::Group);
            write::close(&mut self.out, Container::Indent);
            write::lit(
                &mut self.out,
                match (is_doctype, same_line && !trailing_line_comment) {
                    (true, _) => ">",
                    (false, true) => " />",
                    (false, false) => "/>",
                },
            );
            write::close(&mut self.out, Container::Group);
            return Ok(());
        }

        let first = children.first().copied();
        let last = children.last().copied();
        let is_inline = kind == ElementKind::Regular && !self.is_block(identifier) && !in_pre;
        // Decided before the separators below trim the first text.
        let empty_line = is_empty
            && is_inline
            && children.first().is_some_and(|&f| self.text_starts_ws(f))
            && !in_pre;

        if !trailing_line_comment
            && (is_empty || !hug_start)
            && !same_line
            && !in_pre
            && has_attributes
        {
            self.dedented(write::softline);
        }
        write::close(&mut self.out, Container::Group);
        write::close(&mut self.out, Container::Indent);
        if hug_start && hug_end {
            write::open(&mut self.out, Container::Group);
            if !is_empty {
                write::open(&mut self.out, Container::Indent);
            }
            if !trailing_line_comment {
                write::softline(&mut self.out);
            }
            write::open(&mut self.out, Container::Group);
            write::lit(&mut self.out, ">");
            self.element_body(children, is_empty, empty_line, in_pre, last_in_block)?;
            write::text_parts(&mut self.out, ["</", name]);
            write::close(&mut self.out, Container::Group);
            if !is_empty {
                write::close(&mut self.out, Container::Indent);
            }
            write::close(&mut self.out, Container::Group);
            let omit =
                (is_empty && !same_line) || self.can_omit_softline_before_closing_tag(identifier);
            if !omit {
                write::softline(&mut self.out);
            }
            write::lit(&mut self.out, ">");
            write::close(&mut self.out, Container::Group);
            return Ok(());
        }

        let (sep_start, sep_end): (Line, Line) = if in_pre {
            (nothing, nothing)
        } else {
            let mut sep_start: Line = write::softline;
            let mut sep_end: Line = write::softline;
            let mut did_set_end = false;
            if !hug_start && let Some(f) = first.filter(|&f| self.is_text(f)) {
                let l = last.expect("non-empty");
                if self.text_starts_linebreak(f) && f != l && (!is_inline || self.text_ends_ws(l)) {
                    sep_start = write::hardline;
                    sep_end = write::hardline;
                    did_set_end = true;
                } else if is_inline && self.text_starts_ws(f) {
                    sep_start = write::line;
                }
                self.trim_left(f);
            }
            if !hug_end && let Some(l) = last.filter(|&l| self.is_text(l)) {
                if is_inline && !did_set_end && self.text_ends_ws(l) {
                    sep_end = write::line;
                }
                self.trim_right(l);
            }
            (sep_start, sep_end)
        };

        if hug_start {
            write::open(&mut self.out, Container::Indent);
            if !trailing_line_comment {
                write::softline(&mut self.out);
            }
            write::open(&mut self.out, Container::Group);
            write::lit(&mut self.out, ">");
            self.element_body(children, is_empty, empty_line, in_pre, last_in_block)?;
            write::close(&mut self.out, Container::Group);
            write::close(&mut self.out, Container::Indent);
            sep_end(&mut self.out);
        } else if hug_end {
            write::lit(&mut self.out, ">");
            write::open(&mut self.out, Container::Indent);
            sep_start(&mut self.out);
            write::open(&mut self.out, Container::Group);
            self.element_body(children, is_empty, empty_line, in_pre, last_in_block)?;
            write::text_parts(&mut self.out, ["</", name]);
            write::close(&mut self.out, Container::Group);
            write::close(&mut self.out, Container::Indent);
            if !self.can_omit_softline_before_closing_tag(identifier) {
                write::softline(&mut self.out);
            }
            write::lit(&mut self.out, ">");
            write::close(&mut self.out, Container::Group);
            return Ok(());
        } else {
            write::lit(&mut self.out, ">");
            if is_empty {
                self.element_body(children, is_empty, empty_line, in_pre, last_in_block)?;
            } else {
                write::open(&mut self.out, Container::Indent);
                sep_start(&mut self.out);
                self.element_body(children, is_empty, empty_line, in_pre, last_in_block)?;
                write::close(&mut self.out, Container::Indent);
                sep_end(&mut self.out);
            }
        }
        write::text_parts(&mut self.out, ["</", name, ">"]);
        write::close(&mut self.out, Container::Group);
        Ok(())
    }

    /// `dedent(line)`, which ends the attributes on the tag's own indentation.
    fn dedented(&mut self, line: Line) {
        write::open(&mut self.out, Container::Dedent);
        line(&mut self.out);
        write::close(&mut self.out, Container::Dedent);
    }

    /// The element's `body()`, printed after the separators have trimmed its first/last text.
    fn element_body(
        &mut self,
        children: &[TemplateNodeIdentifier],
        is_empty: bool,
        empty_line: bool,
        in_pre: bool,
        last_in_block: Option<TemplateNodeIdentifier>,
    ) -> R<()> {
        if is_empty {
            if empty_line {
                write::line(&mut self.out);
            } else if self.options.bracket_same_line {
                write::softline(&mut self.out);
            }
            return Ok(());
        }
        let saved = (self.in_pre, self.last_in_block);
        self.last_in_block = last_in_block;
        let printed = if in_pre {
            self.pre(children)
        } else {
            self.in_pre = false;
            self.print_children(children)
        };
        (self.in_pre, self.last_in_block) = saved;
        printed
    }

    /// `printPre`: text verbatim, line breaks as literal lines.
    fn pre(&mut self, children: &[TemplateNodeIdentifier]) -> R<()> {
        let saved = self.in_pre;
        self.in_pre = true;
        for &c in children {
            if let TemplateNode::Text { span } = *self.c.node(c) {
                let source_text = self.source_text;
                self.literal_lines(span.text(source_text));
            } else if let Err(e) = self.node(c) {
                self.in_pre = saved;
                return Err(e);
            }
        }
        self.in_pre = saved;
        self.ignore.next = false;
        Ok(())
    }

    /// `shouldHugStart` / `shouldHugEnd`, for an element that is `in_pre` if it or an ancestor is
    /// a `<pre>` or `<textarea>`.
    pub(super) fn should_hug(
        &self,
        identifier: TemplateNodeIdentifier,
        children: &[TemplateNodeIdentifier],
        start: bool,
        in_pre: bool,
    ) -> bool {
        if self.is_block(identifier) || self.element_name(identifier) == Some("svelte:boundary") {
            return false;
        }
        let Some(&edge) = (if start {
            children.first()
        } else {
            children.last()
        }) else {
            return true;
        };
        if self.options.markup_whitespace_sensitivity == WhitespaceSensitivity::Ignore {
            return false;
        }
        if !self.keeps_edge_whitespace(identifier, in_pre) {
            return false;
        }
        if start {
            !self.text_starts_ws(edge)
        } else {
            !self.text_ends_ws(edge)
        }
    }
}

impl Printer<'_, '_, '_> {
    /// The negation of `canIgnoreElementEdgeWhitespace`: Svelte trims an element's edges except
    /// in preformatted content, a head `<title>` and a component that preserves whitespace, and
    /// strict sensitivity keeps them too.
    fn keeps_edge_whitespace(&self, identifier: TemplateNodeIdentifier, in_pre: bool) -> bool {
        self.options.markup_whitespace_sensitivity == WhitespaceSensitivity::Strict
            || self.preserve_whitespace
            || (self.element_name(identifier) == Some("title") && !self.is_regular(identifier))
            || in_pre
    }

    /// `this=` of `<svelte:component>` or `<svelte:element>`. Svelte reads a string `this` of
    /// `<svelte:element>` into a literal, which the plugin prints in double quotes unless it was
    /// written in braces.
    fn this_binding(&mut self, a: &Attribute, element: bool) -> R<LayoutInstructionIdentifier> {
        let (c, source_text) = (self.c, self.source_text);
        let parts = match a.value {
            AttributeValue::Parts(r) => r.get(&c.parts),
            AttributeValue::True => &[][..],
        };
        let quoted = |value: &str| {
            if value.contains(['"', '&', '\\']) {
                Err(Unsupported::at(
                    "a `this` the plugin would print unescaped",
                    a.span,
                ))
            } else {
                Ok(value.to_owned())
            }
        };
        let text = match *parts {
            [Part::Text(span)] if element => {
                format!("this=\"{}\"", quoted(span.text(source_text))?)
            }
            [Part::Expression { expression, span }] => {
                let literal = element
                    && matches!(
                        c.javascript.get_expression(expression),
                        oxc_ast::ast::Expression::StringLiteral(_)
                    );
                let raw = self.javascript_span(expression);
                // `originalText[tag.start - 1] === '{'`: a literal in braces prints as code.
                if !literal || raw.start_offset == span.start_offset + 1 {
                    // Svelte takes `this` out of the attributes, so the plugin attaches its
                    // comment to an attribute too and prints it twice, once more on each run.
                    if let Some(comment) = (c.tokens.within(a.span).iter())
                        .find(|t| t.kind == TokenType::JavaScriptComment)
                    {
                        return Err(Unsupported::at(
                            "a comment in `this`, which the plugin prints twice",
                            comment.span,
                        ));
                    }
                    let open = self.lit("this={");
                    let e =
                        self.expression_with(expression, false, false, false, Comments::Refused)?;
                    let close = self.lit("}");
                    return Ok(self.cat(&[open, e, close]));
                }
                let value = quoted(&raw.text(source_text)[1..raw.len() as usize - 1])?;
                format!("this=\"{value}\"")
            }
            _ => return Err(Unsupported::at("this `this`", a.span)),
        };
        Ok(self.d().text(&text))
    }
}

impl Printer<'_, '_, '_> {
    /// `canOmitSoftlineBeforeClosingTag`: under `bracketSameLine`, when the element does not hug
    /// what follows it, or is the last child of a block element.
    fn can_omit_softline_before_closing_tag(&self, identifier: TemplateNodeIdentifier) -> bool {
        if !self.options.bracket_same_line {
            return false;
        }
        // `hugsStartOfNextNode`, on the trimmed source the plugin sees.
        let end = self.c.node(identifier).span().end_offset as usize;
        let rest = self.source_text[end..].trim_end_matches(is_ecmascript_whitespace);
        let hugs_next = !rest.is_empty() && !rest.starts_with(is_collapse_ws);
        !hugs_next || self.last_in_block == Some(identifier)
    }
}
