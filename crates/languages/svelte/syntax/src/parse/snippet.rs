use oxc_ast::ast::Expression;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{ParametersIdentifier, SyntaxError};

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
            let start = self.position as u32;
            let limit = self.source_text.len() as u32;
            let (read, end) = (self.builder)
                .read_type_parameters_at(start, limit, self.source_type())
                .or_else(|error| self.header_failure(error))?;
            type_parameters = Some(Span::new(start, end));
            generics = Some(read);
            // The parameters' read replaces the tokens this one records.
            self.eat_token(TokenType::TypeParameters, (end - start) as usize);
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
        let start = self.position as u32;
        let limit = self.source_text.len() as u32;
        let (parameters, end) = (self.builder)
            .read_parameters_at(start, limit, self.source_type())
            .or_else(|error| self.header_failure(error))?;
        self.javascript_region(start, end);
        Ok(parameters)
    }

    /// Svelte's error for a list acorn cannot read, which reads one that runs to the end of the
    /// input as unclosed.
    #[cold]
    fn header_failure<T>(&self, error: SyntaxError) -> ParseResult<T> {
        let failure = javascript_failure(error);
        if failure.span.start_offset as usize == self.source_text.len() {
            return self.unexpected_eof();
        }
        Err(failure)
    }
}
