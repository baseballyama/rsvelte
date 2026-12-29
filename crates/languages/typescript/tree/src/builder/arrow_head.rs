use oxc_ast::ast::{ArrowFunctionExpression, Expression, FormalParameter};
use oxc_parser::Parser;
use oxc_parser::config::TokensParserConfig;
use oxc_span::SourceType;
use rsvelte_kernel::source::positions::Span;

use super::{Part, TreeBuilder, parentheses, refused};
use crate::syntax_error::SyntaxError;
use crate::{ParametersIdentifier, TypeParametersIdentifier};

/// What [`TreeBuilder::read_arrow_head`] reads.
#[derive(Clone, Copy)]
enum Head {
    Parameters,
    TypeParameters,
    BindingPattern,
}

impl<'a> TreeBuilder<'a> {
    /// Parses the parameter list that starts with the `(` at `start` in the document up to
    /// `limit`, as svelte reads a snippet's, and returns where it ends.
    ///
    /// # Errors
    ///
    /// The first syntax error in the list.
    pub fn read_parameters_at(
        &mut self,
        start: u32,
        limit: u32,
        source_type: SourceType,
    ) -> Result<(ParametersIdentifier, u32), SyntaxError> {
        let (arrow, end) = self.read_arrow_head(start, limit, source_type, Head::Parameters)?;
        let identifier = self.parameters.push(arrow.params.unbox());
        Ok((identifier, end))
    }

    /// Parses the type parameter list that starts with the `<` at `start` in the document up
    /// to `limit`, as svelte reads a snippet's, and returns where it ends.
    ///
    /// # Errors
    ///
    /// The first syntax error in the list.
    pub fn read_type_parameters_at(
        &mut self,
        start: u32,
        limit: u32,
        source_type: SourceType,
    ) -> Result<(TypeParametersIdentifier, u32), SyntaxError> {
        let (arrow, end) = self.read_arrow_head(start, limit, source_type, Head::TypeParameters)?;
        let Some(parameters) = arrow.type_parameters else {
            return Err(refused("expected type parameters", Span::new(start, end)));
        };
        let identifier = self.type_parameters.push(parameters.unbox());
        Ok((identifier, end))
    }

    /// Parses the binding pattern that starts at `start` in the document up to `limit`, and its
    /// type annotation, as svelte reads a block's, and returns where it ends.
    ///
    /// # Errors
    ///
    /// The first syntax error in the pattern.
    pub fn read_pattern_at(
        &mut self,
        start: u32,
        limit: u32,
        source_type: SourceType,
    ) -> Result<(FormalParameter<'a>, u32), SyntaxError> {
        let (arrow, end) = self.read_arrow_head(start, limit, source_type, Head::BindingPattern)?;
        let pattern = arrow.params.unbox().items.into_iter().next();
        let refusal = || refused("expected a pattern", Span::new(start, end));
        Ok((pattern.ok_or_else(refusal)?, end))
    }

    /// What `head` names at `start`, as oxc gives it: the head of an arrow function without a
    /// body, as acorn's `parseFunctionParams` fills one.
    fn read_arrow_head(
        &mut self,
        start: u32,
        limit: u32,
        source_type: SourceType,
        head: Head,
    ) -> Result<(ArrowFunctionExpression<'a>, u32), SyntaxError> {
        let text = &self.source_text[..limit as usize];
        let parser = Parser::new(self.allocator, text, source_type)
            .with_options(parentheses::options())
            .with_config(TokensParserConfig);
        let read = match head {
            Head::Parameters => parser.parse_parameters_at(start),
            Head::TypeParameters => parser.parse_type_parameters_at(start),
            Head::BindingPattern => parser.parse_binding_pattern_at(start),
        };
        let parsed = read.map_err(|error| self.fatal(error, (text, start, 0), source_type))?;
        let part = Part::Expression(&parsed.expression);
        self.check(
            &parsed.diagnostics,
            (text, start, 0),
            (
                &parsed.tokens,
                parsed.next_token,
                &parsed.irregular_whitespaces,
            ),
            (part, source_type),
        )?;
        // oxc has read up to the next token, whose comments the host reads.
        let mut comments = parsed.comments;
        let inside = comments.partition_point(|comment| comment.span.start < parsed.end);
        comments.truncate(inside);
        self.comments.extend_from_slice(&comments);
        self.record(
            parsed.tokens.into_arena_slice(),
            comments.into_arena_slice(),
            0,
        );
        let Expression::ArrowFunctionExpression(arrow) = parsed.expression else {
            return Err(refused("expected a pattern", Span::new(start, parsed.end)));
        };
        Ok((arrow.unbox(), parsed.end))
    }
}
