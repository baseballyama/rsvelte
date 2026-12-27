use rsvelte_kernel::source::positions::Span;

use super::element_rules::closing_tag_omitted;
use super::{AutoClosed, End, ParseResult, Parser, element, is_void};
use crate::syntax_tree::{Range, TemplateNode, TemplateNodeIdentifier, TokenType};

impl Parser<'_, '_> {
    /// The children up to `end`. Elements and blocks nest through here, so the stack grows as the
    /// markup nests and the depth is checked in one place.
    pub(super) fn fragment(&mut self, end: End<'_>) -> ParseResult<Range> {
        if self.depth == super::MAX_NESTING {
            return self.err("parse_error", "elements and blocks nest too deeply");
        }
        self.depth += 1;
        let children = rsvelte_kernel::performance::stack::grow(|| self.children(end));
        self.depth -= 1;
        children
    }

    fn children(&mut self, end: End<'_>) -> ParseResult<Range> {
        let children_start = self.pending_children.len();
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                // Upstream reports the innermost open node's first character, as an element only
                // for a `RegularElement`. The loose parser leaves it open.
                return match end {
                    End::Eof => Ok(self.finish_children(children_start)),
                    _ if self.loose() => Ok(self.finish_children(children_start)),
                    End::Tag {
                        name,
                        regular: true,
                        start,
                    } => Self::err_at(
                        Span::new(start, start + 1),
                        "element_unclosed",
                        format_args!("`<{name}>` was left open"),
                    ),
                    End::Tag { start, .. } | End::Block { start } => Self::err_at(
                        Span::new(start, start + 1),
                        "block_unclosed",
                        "Block was left open",
                    ),
                };
            }
            let child = match rest.as_bytes()[0] {
                b'<' if rest.starts_with("</") => {
                    // The loose parser ends a block at an ancestor's end tag.
                    let closes = match end {
                        End::Tag { .. } => true,
                        End::Block { .. } => self.loose(),
                        End::Eof => false,
                    };
                    if closes {
                        return Ok(self.finish_children(children_start));
                    }
                    if self.editor() {
                        self.stray_end_tag();
                        continue;
                    }
                    return self.stray_closing_tag();
                }
                b'<' if rest.starts_with("<!--") => self.comment()?,
                b'<' => {
                    if let End::Tag {
                        name,
                        regular: true,
                        ..
                    } = end
                        && closing_tag_omitted(name, || element::peek_tag_name(&rest[1..]))
                    {
                        return Ok(self.finish_children(children_start));
                    }
                    // Upstream checks a start tag against the element it is in, once: the start
                    // tag that closed a child opens here, whatever this element holds.
                    let mut read = self.element(matches!(end, End::Eof))?;
                    while let Some(element::Read {
                        element,
                        closed_by_start_tag: true,
                    }) = read
                    {
                        self.pending_children.push(element);
                        read = self.element(matches!(end, End::Eof))?;
                    }
                    match read {
                        Some(read) => read.element,
                        None => continue,
                    }
                }
                b'{' if self.unfinished_tag() => continue,
                b'{' if self.at_block_continuation() => {
                    // The loose parser ends a regular element at an ancestor block's closing tag.
                    let closes = match end {
                        End::Block { .. } => true,
                        End::Tag { regular, .. } => {
                            regular && self.loose() && self.at_block_close()
                        }
                        End::Eof => false,
                    };
                    if !closes && self.editor() {
                        self.pass_tag();
                        continue;
                    }
                    if !closes {
                        return self.stray_block_continuation();
                    }
                    return Ok(self.finish_children(children_start));
                }
                b'{' => self.tag()?,
                _ => self.text(),
            };
            self.pending_children.push(child);
        }
    }

    /// An end tag that closes no open element, which an editor's parse reads past.
    fn stray_end_tag(&mut self) {
        self.eat_token(TokenType::EndTagOpen, 2);
        self.tag_name();
        self.skip_ws();
        if self.peek() == Some(b'>') {
            self.eat_token(TokenType::TagEnd, 1);
        }
    }

    /// Upstream's error for `</name>` with no element of its own open, or one that would pop an
    /// element upstream does not close implicitly.
    pub(super) fn stray_closing_tag<T>(&mut self) -> ParseResult<T> {
        let start = self.position as u32;
        // Upstream's `read_until` stops at the trimmed end before it reads the name; the loose
        // parser reads no name there.
        if self.position + 2 >= self.source_text.len() && !self.loose() {
            return self.unexpected_eof();
        }
        let name = element::peek_tag_name(&self.rest()[2..]);
        self.position += 2 + name.len();
        self.skip_ws();
        if self.peek() != Some(b'>') {
            return self.expected_token(">");
        }
        let at = Span::new(start, start);
        if is_void(name) {
            return Self::err_at(
                at,
                "void_element_invalid_content",
                "Void elements cannot have children or closing tags",
            );
        }
        if let Some(AutoClosed { by, .. }) = self.auto_closed.filter(|a| a.name == name) {
            return Self::err_at(
                at,
                "element_invalid_closing_tag_autoclosed",
                format_args!(
                    "`</{name}>` attempted to close element that was already automatically closed \
                     by `<{by}>` (cannot nest `<{by}>` inside `<{name}>`)"
                ),
            );
        }
        Self::err_at(
            at,
            "element_invalid_closing_tag",
            format_args!("`</{name}>` attempted to close an element that was not open"),
        )
    }

    /// Upstream's error for `{:…}` or `{/…}` outside a block, at the `:` or `/`.
    fn stray_block_continuation<T>(&self) -> ParseResult<T> {
        let at = self.sigil();
        if self.source_text[at.start_offset as usize..].starts_with('/') {
            Self::err_at(at, "block_unexpected_close", "Unexpected block closing tag")
        } else {
            Self::err_at(
                at,
                "block_invalid_continuation_placement",
                "{:...} block is invalid at this position (did you forget to close the preceding \
                 element or block?)",
            )
        }
    }

    /// Whether a `{:…}` clause or a `{/…}` closing tag is here.
    fn at_block_continuation(&self) -> bool {
        self.block_sigil()
            .is_some_and(|after| after.starts_with(':') || is_close(after))
    }

    /// Whether a `{/…}` closing tag is here.
    pub(super) fn at_block_close(&self) -> bool {
        self.block_sigil().is_some_and(is_close)
    }

    /// The text from the sigil of the tag here.
    pub(super) fn block_sigil(&self) -> Option<&str> {
        let after = self.rest().strip_prefix('{')?;
        Some(super::whitespace::trim_whitespace_start(after))
    }

    fn text(&mut self) -> TemplateNodeIdentifier {
        let start_offset = self.position;
        let rest = self.rest();
        let len = memchr::memchr2(b'<', b'{', rest.as_bytes()).unwrap_or(rest.len());
        self.position += len;
        self.words(TokenType::Text, start_offset);
        self.push_node(TemplateNode::Text {
            span: Span::new(start_offset as u32, self.position as u32),
        })
    }

    fn comment(&mut self) -> ParseResult<TemplateNodeIdentifier> {
        let start_offset = self.position;
        // The `-->` is read after the `<!--`, so `<!-->` opens a comment and does not close one.
        let data_start = start_offset + "<!--".len();
        let after_opener = &self.source_text.as_bytes()[data_start..];
        let Some(len) = memchr::memmem::find(after_opener, b"-->") else {
            // Upstream reads to the end before it requires the `-->`, and cannot start to read
            // at the end, but for the loose parser.
            if data_start == self.source_text.len() && !self.loose() {
                return self.unexpected_eof();
            }
            self.position = self.source_text.len();
            if self.editor() {
                self.token(TokenType::MarkupComment, start_offset);
                let end = self.position as u32;
                return Ok(self.push_node(TemplateNode::Comment {
                    span: Span::new(start_offset as u32, end),
                    data: Span::new(data_start as u32, end),
                }));
            }
            return self.expected_token("-->");
        };
        let data = Span::new(data_start as u32, (data_start + len) as u32);
        self.position = data_start + len + "-->".len();
        self.token(TokenType::MarkupComment, start_offset);
        Ok(self.push_node(TemplateNode::Comment {
            span: Span::new(start_offset as u32, self.position as u32),
            data,
        }))
    }
}

/// Whether `after`, the text from a tag's sigil, is the `/` of a closing tag, not a comment.
fn is_close(after: &str) -> bool {
    after.starts_with('/') && !after.starts_with("/*") && !after.starts_with("//")
}

#[cfg(test)]
mod tests;
