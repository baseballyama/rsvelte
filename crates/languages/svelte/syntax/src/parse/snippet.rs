use oxc_ast::ast::Expression;
use oxc_parser::Kind;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::ParametersIdentifier;

use super::identifier::match_bracket;
use super::javascript::javascript_failure;
use super::{End, ParseResult, Parser};
use crate::syntax_tree::{TemplateNode, TemplateNodeIdentifier, TokenType};

impl Parser<'_, '_> {
    pub(super) fn snippet_block(
        &mut self,
        start_offset: usize,
    ) -> ParseResult<TemplateNodeIdentifier> {
        let name = if self.loose() && self.binding_name_len()? == 0 {
            // The loose parser reads a snippet still without its name as one named "".
            let here = oxc_span::Span::new(self.position as u32, self.position as u32);
            let name = Expression::new_identifier(here, "", &self.builder.nodes());
            self.builder.keep_expression(name)
        } else {
            self.identifier()?
        };
        self.skip_ws();
        let mut type_parameters = None;
        let mut generics = None;
        if self.typescript && self.peek() == Some(b'<') {
            let len = match match_bracket(self.rest(), b'<', b'>') {
                Ok(len) => len,
                Err(why) => return self.unmatched(why),
            };
            type_parameters = Some(Span::new(
                self.position as u32,
                (self.position + len) as u32,
            ));
            // Svelte only skips the list, so one that does not parse declares nothing; the
            // parameters' read below replaces the tokens this one records.
            let inner = Span::new(self.position as u32 + 1, (self.position + len - 1) as u32);
            generics = self.builder.type_parameters(inner, self.source_type()).ok();
            self.eat_token(TokenType::TypeParameters, len);
            self.skip_ws();
        }
        let parameters = self.snippet_parameters()?;
        self.close_mustache()?;
        let body = self.fragment(End::Block {
            start: start_offset as u32,
        })?;
        let close = self.block_end("snippet")?;
        let span = Span::new(start_offset as u32, close.end);
        let node = TemplateNode::Snippet {
            name,
            type_parameters,
            generics,
            parameters,
            body,
            span,
        };
        Ok(self.push_closed(node, close))
    }

    fn snippet_parameters(&mut self) -> ParseResult<ParametersIdentifier> {
        if self.peek() != Some(b'(') {
            // The loose parser reads a snippet still without its list as one with no parameters.
            if self.loose() {
                let here = Span::new(self.position as u32, self.position as u32);
                let parameters = self.builder.parameters(here, self.source_type());
                return parameters.map_err(javascript_failure);
            }
            return self.expected_token("(");
        }
        self.eat_token(TokenType::JavaScript(Kind::LParen), 1);
        let start = self.position;
        let mut depth = 1usize;
        let bytes = self.source_text.as_bytes();
        let mut i = start;
        while i < bytes.len() {
            match bytes[i] {
                b'(' => depth += 1,
                b')' if depth == 1 => break,
                b')' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        if i == bytes.len() {
            let end = self.source_text.len() as u32;
            return Self::err_at(Span::new(end, end), "expected_token", "Expected token )");
        }
        let span = Span::new(start as u32, i as u32);
        let source_type = self.source_type();
        let parameters = (self.builder)
            .parameters(span, source_type)
            .map_err(javascript_failure)?;
        self.javascript_region(span.start_offset, span.end_offset);
        self.position = i;
        self.eat_token(TokenType::JavaScript(Kind::RParen), 1);
        Ok(parameters)
    }
}
