use oxc_ast::ast::Expression;
use oxc_parser::Kind;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::characters::is_ecmascript_whitespace;
use rsvelte_kernel::source::positions::Span;

use super::{ParseResult, Parser, StartTagEnd, svelte_error};
use crate::syntax_tree::{Attribute, AttributeKind, AttributeValue, Part, Range, TokenType};

/// Upstream `get_directive_type`.
fn directive_kind(prefix: &str) -> Option<AttributeKind> {
    Some(match prefix {
        "use" => AttributeKind::Use,
        "animate" => AttributeKind::Animate,
        "bind" => AttributeKind::Bind,
        "class" => AttributeKind::Class,
        "style" => AttributeKind::Style,
        "on" => AttributeKind::On,
        "let" => AttributeKind::Let,
        "in" => AttributeKind::Transition {
            intro: true,
            outro: false,
        },
        "out" => AttributeKind::Transition {
            intro: false,
            outro: true,
        },
        "transition" => AttributeKind::Transition {
            intro: true,
            outro: true,
        },
        _ => return None,
    })
}

/// Upstream's `unique_names` namespaces: `bind:x` names `x` as an attribute does, while `class:x`
/// and `style:x` each have their own.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Unique {
    Attribute,
    Class,
    Style,
}

impl Parser<'_, '_> {
    /// Upstream raises `attribute_duplicate` as it reads a start tag; `this` may repeat.
    pub(super) fn unique(&mut self, namespace: Unique, name: Span, span: Span) -> ParseResult<()> {
        let name = name.text(self.source_text);
        if self.unique_names.contains(&(namespace, name)) {
            return Self::err_at(span, "attribute_duplicate", "Attributes need to be unique");
        }
        if name != "this" {
            self.unique_names.insert((namespace, name));
        }
        Ok(())
    }

    fn unique_attribute(&mut self, a: &Attribute) -> ParseResult<()> {
        let (namespace, name) = match a.kind {
            AttributeKind::Attribute => (Unique::Attribute, a.name),
            AttributeKind::Bind => (Unique::Attribute, self.directive_name(a)),
            AttributeKind::Class => (Unique::Class, self.directive_name(a)),
            AttributeKind::Style => (Unique::Style, self.directive_name(a)),
            _ => return Ok(()),
        };
        self.unique(namespace, name, a.span)
    }

    fn directive_name(&self, a: &Attribute) -> Span {
        let Some(name) = a.directive_name(&self.component.modifiers) else {
            unreachable!("a directive has a name")
        };
        name
    }

    pub(super) fn attributes(&mut self) -> ParseResult<(Range, StartTagEnd)> {
        let start = self.component.attributes.len();
        self.unique_names.clear();
        loop {
            self.skip_ws();
            let attribute = match self.peek() {
                Some(b'>') => {
                    self.eat_token(TokenType::TagEnd, 1);
                    return Ok((self.attributes_since(start), StartTagEnd::Close));
                }
                Some(b'/') if self.rest().starts_with("/>") => {
                    self.eat_token(TokenType::SelfClose, 2);
                    return Ok((self.attributes_since(start), StartTagEnd::SelfClose));
                }
                Some(b'/') if self.at_tag_comment() => {
                    self.tag_comment();
                    continue;
                }
                // Upstream ends the attributes at a `/` and then requires the `>` right after it.
                None | Some(b'/') => None,
                Some(b'{') => self.brace_attribute()?,
                Some(_) => self.attribute()?,
            };
            let Some(attribute) = attribute else {
                if self.loose() {
                    return Ok(self.open_start_tag(start));
                }
                if self.position >= self.source_text.len() {
                    return self.unexpected_eof();
                }
                self.position += usize::from(self.peek() == Some(b'/'));
                return self.expected_token(">");
            };
            self.unique_attribute(&attribute)?;
            self.component.attributes.push(attribute);
        }
    }

    /// The attributes since `start` of a start tag that does not close, ended as upstream's loose
    /// parser ends it: before what of the next tag or block it read as an attribute, or after the
    /// whitespace here.
    fn open_start_tag(&mut self, start: usize) -> (Range, StartTagEnd) {
        // Upstream takes a `/` here as the start tag's.
        if self.peek() == Some(b'/') {
            self.position += 1;
        }
        let source = self.source_text.as_bytes();
        let at = self.position;
        let last = self.component.attributes[start..].last();
        if let Some(last) = last
            .filter(|a| a.kind == AttributeKind::Attribute && a.name.text(self.source_text) == "<")
        {
            self.position = last.span.start_offset as usize;
            self.component.attributes.pop();
        } else if source[..at].ends_with(b"{/") {
            self.position -= 2;
        } else if source[..at].ends_with(b"{") && matches!(source.get(at), Some(b'#' | b'@' | b':'))
        {
            self.position -= 1;
        } else {
            self.skip_ws();
        }
        self.rewind_tokens(self.position as u32);
        (self.attributes_since(start), StartTagEnd::Open)
    }

    fn at_tag_comment(&self) -> bool {
        self.rest().starts_with("//") || self.rest().starts_with("/*")
    }

    fn tag_comment(&mut self) {
        let start_offset = self.position;
        let end = if self.rest().starts_with("//") {
            self.rest().find('\n').unwrap_or_else(|| self.rest().len())
        } else {
            // Upstream reads to the `*/` after the `/*`, or to the end, where the tag is left open.
            let after_opener = &self.rest()["/*".len()..];
            after_opener
                .find("*/")
                .map_or_else(|| self.rest().len(), |len| "/*".len() + len + "*/".len())
        };
        self.position += end;
        self.token(TokenType::JavaScriptComment, start_offset);
        let span = Span::new(start_offset as u32, self.position as u32);
        self.component.tag_comments.push(span);
    }

    fn attributes_since(&self, start: usize) -> Range {
        Range::since(&self.component.attributes, start)
    }

    pub(super) fn parts_since(&self, start: usize) -> Range {
        Range::since(&self.component.parts, start)
    }

    /// The attribute in braces here, or none where the loose parser reads the tag of a block.
    fn brace_attribute(&mut self) -> ParseResult<Option<Attribute>> {
        let start_offset = self.position;
        self.eat_token(TokenType::MustacheOpen, 1);
        self.skip_ws();
        let kind = if self.eat_word(TokenType::BlockKeyword, "@attach") {
            self.require_ws()?;
            AttributeKind::Attach
        } else if self.eat_word(TokenType::JavaScript(Kind::Dot3), "...") {
            AttributeKind::Spread
        } else {
            AttributeKind::Attribute
        };
        let name_start = self.position as u32;
        let name_end = name_start + super::identifier::identifier_len(self.rest()) as u32;
        let expression = if kind == AttributeKind::Attribute {
            if self.binding_name_len()? == 0 {
                match self.peek() {
                    // The start tag is left open, and the tag is a block's.
                    Some(b'#' | b'/' | b'@' | b':') if self.loose() => return Ok(None),
                    // `{}`, being typed: a shorthand without a name.
                    Some(b'}') if self.loose() => {}
                    _ => {
                        let at = Span::new(start_offset as u32, start_offset as u32);
                        return Self::err_at(
                            at,
                            "attribute_empty_shorthand",
                            "Attribute shorthand cannot be empty",
                        );
                    }
                }
                let at = oxc_span::Span::new(name_start, name_start);
                let unnamed = Expression::new_identifier(at, "", &self.builder.nodes());
                self.builder.keep_expression(unnamed)
            } else {
                self.identifier()?
            }
        } else {
            self.expression()?
        };
        self.close_mustache()?;
        let span = Span::new(start_offset as u32, self.position as u32);
        let parts = self.component.parts.len();
        self.component
            .parts
            .push(Part::Expression { expression, span });
        let name = if kind == AttributeKind::Attribute {
            Span::new(name_start, name_end)
        } else {
            Span::new(start_offset as u32, start_offset as u32)
        };
        Ok(Some(Attribute {
            kind,
            name,
            modifiers: Range::default(),
            target: None,
            value: AttributeValue::Parts(self.parts_since(parts)),
            span,
            quoted: false,
            shorthand: kind == AttributeKind::Attribute,
        }))
    }

    /// The attribute here, or none where no name starts.
    fn attribute(&mut self) -> ParseResult<Option<Attribute>> {
        let start_offset = self.position;
        self.position += attribute_name_len(self.rest());
        let name = Span::new(start_offset as u32, self.position as u32);
        if name.is_empty() {
            return Ok(None);
        }
        self.token(TokenType::AttributeName, start_offset);
        let name_text = name.text(self.source_text);
        let kind = name_text
            .find(':')
            .and_then(|colon| directive_kind(&name_text[..colon]))
            .unwrap_or(AttributeKind::Attribute);
        let modifiers_start = self.component.modifiers.len();
        if let Some(prefix) = kind.prefix_len() {
            let after = &name_text[prefix as usize..];
            let mut at = name.start_offset + prefix;
            for (i, piece) in after.split('|').enumerate() {
                if i > 0 {
                    self.component
                        .modifiers
                        .push(Span::new(at, at + piece.len() as u32));
                }
                at += piece.len() as u32 + 1;
            }
        }
        let modifiers = Range::since(&self.component.modifiers, modifiers_start);
        let mut attribute = Attribute {
            kind,
            name,
            modifiers,
            target: None,
            value: AttributeValue::True,
            span: name,
            quoted: false,
            shorthand: false,
        };
        let directive = attribute.directive_name(&self.component.modifiers);
        let name_end = self.position;
        self.skip_ws();
        let end_offset = if self.peek() == Some(b'=') {
            self.eat_token(TokenType::Eq, 1);
            self.skip_ws();
            self.attribute_value(&mut attribute)?;
            self.position
        } else {
            if matches!(self.peek(), Some(b'"' | b'\'')) {
                return self.expected_token("=");
            }
            // The whitespace belongs to the start tag, not to the attribute.
            name_end
        };
        attribute.span = Span::new(start_offset as u32, end_offset as u32);
        // Upstream reads the value first and names the whole attribute, modifiers too.
        if let Some(empty) = directive.filter(|d| d.is_empty()) {
            return Self::err_at(
                Span::new(name.start_offset, empty.start_offset),
                "directive_missing_name",
                format_args!("`{name_text}` name cannot be empty"),
            );
        }
        if let Some(directive) = directive {
            self.directive(&mut attribute, directive)?;
        }
        Ok(Some(attribute))
    }

    fn attribute_value(&mut self, attribute: &mut Attribute) -> ParseResult<()> {
        let start = self.component.parts.len();
        if self.rest().starts_with("/>") {
            // `a=/>` is the text `/`.
            let at = self.position as u32;
            self.eat_token(TokenType::AttributeText, 1);
            self.component.parts.push(Part::Text(Span::new(at, at + 1)));
        } else {
            match self.peek() {
                Some(q @ (b'"' | b'\'')) => {
                    attribute.quoted = true;
                    let quote = quote_token(q);
                    self.eat_token(quote, 1);
                    self.sequence(Some(q))
                        .map_err(|e| self.unclosed_before_tag_end(e, q))?;
                    if self.component.parts.len() == start {
                        let at = self.position as u32;
                        self.component.parts.push(Part::Text(Span::new(at, at)));
                    }
                    self.eat_token(quote, 1);
                }
                Some(_) => {
                    self.sequence(None)
                        .map_err(|e| self.unclosed_before_tag_end(e, b'}'))?;
                    if self.component.parts.len() == start {
                        return self.err("expected_attribute_value", "Expected attribute value");
                    }
                }
                None => return self.err("expected_attribute_value", "Expected attribute value"),
            }
        }
        attribute.value = AttributeValue::Parts(self.parts_since(start));
        Ok(())
    }
}

impl Parser<'_, '_> {
    /// Upstream's error for a value whose expression acorn rejects at the `>` of a `/>`: the value
    /// did not close before the tag did, so the `closing` token is missing there.
    #[cold]
    fn unclosed_before_tag_end(&self, error: Diagnostic, closing: u8) -> Diagnostic {
        let at = error.span.start_offset as usize;
        // Oxc rejects an unterminated regular expression at its `/`, acorn just past it.
        let at = if self.source_text.get(at..at + 2) == Some("/>") {
            at + 1
        } else {
            at
        };
        let before_tag_end = at > 0 && self.source_text.get(at - 1..=at) == Some("/>");
        if error.code != "js_parse_error" || !before_tag_end {
            return error;
        }
        let message = format!("Expected token {}", char::from(closing));
        svelte_error("expected_token", message, Span::new(at as u32, at as u32))
    }
}

/// Upstream `regex_token_ending_character`, `/[\s=/>"']/`.
pub(super) fn attribute_name_len(text: &str) -> usize {
    text.find(|c| is_ecmascript_whitespace(c) || matches!(c, '=' | '>' | '/' | '"' | '\''))
        .unwrap_or(text.len())
}

/// The token of the quote `q`, `"` or `'`.
pub(super) const fn quote_token(q: u8) -> TokenType {
    if q == b'"' {
        TokenType::DoubleQuote
    } else {
        TokenType::SingleQuote
    }
}

#[cfg(test)]
mod tests;
