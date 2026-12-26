use oxc_ast::ast::{ArrowFunctionExpression, Expression};
use oxc_parser::Parser;
use oxc_parser::config::TokensParserConfig;
use oxc_span::SourceType;
use rsvelte_kernel::source::positions::Span;

use super::{Part, TreeBuilder, parentheses, refused};
use crate::syntax_error::SyntaxError;
use crate::{ParametersIdentifier, TypeParametersIdentifier};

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
        let (arrow, end) = self.read_arrow_head(start, limit, source_type, false)?;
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
        let (arrow, end) = self.read_arrow_head(start, limit, source_type, true)?;
        let Some(parameters) = arrow.type_parameters else {
            return Err(refused("expected type parameters", Span::new(start, end)));
        };
        let identifier = self.type_parameters.push(parameters.unbox());
        Ok((identifier, end))
    }

    /// The list at `start`, or with `types` the type parameter list, as oxc gives it: the head
    /// of an arrow function without a body, as acorn's `parseFunctionParams` fills one.
    fn read_arrow_head(
        &mut self,
        start: u32,
        limit: u32,
        source_type: SourceType,
        types: bool,
    ) -> Result<(ArrowFunctionExpression<'a>, u32), SyntaxError> {
        let text = &self.source_text[..limit as usize];
        let parser = Parser::new(self.allocator, text, source_type)
            .with_options(parentheses::options(!types))
            .with_config(TokensParserConfig);
        let read = if types {
            parser.parse_type_parameters_at(start)
        } else {
            parser.parse_parameters_at(start)
        };
        let mut parsed = read.map_err(|error| self.fatal(error, (text, start, 0), source_type))?;
        if !types {
            parentheses::strip(
                self.allocator,
                &mut parsed.expression,
                0,
                &mut self.parentheses,
            );
        }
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
        self.comments.extend_from_slice(&parsed.comments);
        self.record(
            parsed.tokens.into_arena_slice(),
            parsed.comments.into_arena_slice(),
            0,
        );
        let Expression::ArrowFunctionExpression(arrow) = parsed.expression else {
            return Err(refused("expected a pattern", Span::new(start, parsed.end)));
        };
        Ok((arrow.unbox(), parsed.end))
    }
}
