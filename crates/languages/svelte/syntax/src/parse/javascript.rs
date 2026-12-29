use oxc_ast::ast::Expression;
use oxc_span::GetSpan;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{ExpressionIdentifier, SyntaxError};

use super::identifier::identifier_len;
use super::loose::find_matching_bracket;
use super::{ParseResult, Parser, javascript_error, svelte_error};
use crate::names::is_reserved;
use crate::syntax_tree::TokenType;

impl<'a> Parser<'a, '_> {
    /// Svelte's error for JavaScript in the template that acorn cannot read, which reads the rest
    /// of the input when nothing ends it.
    #[cold]
    pub(super) fn template_failure(&self, error: SyntaxError) -> Diagnostic {
        let failure = javascript_failure(error);
        // A pattern is read inside brackets, whose own error lies past the input.
        if failure.span.start_offset as usize >= self.source_text.len() {
            return self.end_of_input();
        }
        failure
    }

    pub(super) fn close_mustache(&mut self) -> ParseResult<()> {
        self.skip_ws();
        if self.peek() != Some(b'}') {
            return self.expected_token("}");
        }
        self.eat_token(TokenType::MustacheClose, 1);
        Ok(())
    }

    pub(super) fn expression(&mut self) -> ParseResult<ExpressionIdentifier> {
        let expression = self.read_expression()?;
        Ok(self.builder.keep_expression(expression))
    }

    /// The expression here, for a caller that takes it apart.
    pub(super) fn read_expression(&mut self) -> ParseResult<Expression<'a>> {
        self.read_expression_in(b'{')
    }

    /// The expression here, inside the bracket `open`. The loose parser reads one that does not
    /// parse as an empty identifier, up to the bracket that closes `open`, as upstream does.
    pub(super) fn read_expression_in(&mut self, open: u8) -> ParseResult<Expression<'a>> {
        let (start, tokens, mark) = (
            self.position,
            self.component.tokens.len(),
            self.builder.mark(),
        );
        self.read_strict_expression().or_else(|error| {
            let failed = error.span.start_offset;
            self.unread_expression(start, (tokens, mark, failed), open)
                .ok_or(error)
        })
    }

    /// The loose parser's expression for one at `start` that does not parse: an identifier
    /// without a name, up to the bracket that closes `open`, as upstream's
    /// `get_loose_identifier`. `tokens` and `mark` are what was read before it, and acorn failed
    /// at `failed`, keeping the comments it read before.
    pub(super) fn unread_expression(
        &mut self,
        start: usize,
        (tokens, mark, failed): (usize, usize, u32),
        open: u8,
    ) -> Option<Expression<'a>> {
        if !self.loose() {
            return None;
        }
        let end = find_matching_bracket(self.source_text, start, open)?;
        self.builder.rewind_refused(mark, start as u32, failed);
        self.component.tokens.truncate(tokens);
        self.position = end;
        // One token for the text no parser read.
        self.token(TokenType::JavaScript(oxc_parser::Kind::Undetermined), start);
        let span = oxc_span::Span::new(start as u32, end as u32);
        Some(Expression::new_identifier(span, "", &self.builder.nodes()))
    }

    /// The expression here, which even the loose parser requires to parse.
    pub(super) fn read_strict_expression(&mut self) -> ParseResult<Expression<'a>> {
        self.skip_ws();
        self.read_expression_before(self.source_text.len() as u32)
    }

    /// The expression here, read as if the component ended at `limit`.
    pub(super) fn read_expression_before(&mut self, limit: u32) -> ParseResult<Expression<'a>> {
        let start_offset = self.position as u32;
        let source_type = self.source_type();
        let (expression, next) =
            match self
                .builder
                .read_expression_before(start_offset, limit, source_type)
            {
                Ok(read) => read,
                Err(error) => {
                    let Some(stop) = error.acorn_stops_at else {
                        return Err(self.template_failure(error));
                    };
                    // Acorn's expression ends where it stops, and the template goes on from there.
                    let head = self.builder.refused_head();
                    let truncated = (!head.is_some_and(|head| head.always)).then(|| {
                        (self.builder).read_expression_before(start_offset, stop, source_type)
                    });
                    match (truncated, head) {
                        (Some(Ok((expression, _))), _) => (expression, stop),
                        // The template rejects what follows a head only acorn reads.
                        (_, Some(head)) => {
                            let expression = self.builder.expression_before_arrow(
                                start_offset,
                                head,
                                source_type,
                            );
                            self.position = stop as usize;
                            self.token(
                                TokenType::JavaScript(oxc_parser::Kind::Undetermined),
                                start_offset as usize,
                            );
                            return Ok(expression);
                        }
                        // Inside brackets the operand alone does not parse, and acorn fails at
                        // the stop.
                        _ => return Err(unexpected_token(stop)),
                    }
                }
            };
        self.javascript_region(start_offset, next);
        Ok(expression)
    }

    pub(super) fn identifier(&mut self) -> ParseResult<ExpressionIdentifier> {
        let start_offset = self.position;
        let len = self.binding_name_len()?;
        if len == 0 {
            return self.err("expected_identifier", "Expected an identifier");
        }
        let span = Span::new(start_offset as u32, (start_offset + len) as u32);
        self.expression_in(span)
    }

    /// The length of the name here, which upstream `read_identifier` refuses to be a reserved word.
    pub(super) fn binding_name_len(&self) -> ParseResult<usize> {
        let len = identifier_len(self.rest());
        let word = &self.rest()[..len];
        if is_reserved(word) {
            return self.err(
                "unexpected_reserved_word",
                format_args!("'{word}' is a reserved word in JavaScript and cannot be used here"),
            );
        }
        Ok(len)
    }

    /// The expression that is all of `span`.
    pub(super) fn expression_in(&mut self, span: Span) -> ParseResult<ExpressionIdentifier> {
        self.position = span.start_offset as usize;
        let expression = self.read_expression_before(span.end_offset)?;
        if expression.span().end != span.end_offset {
            return Self::err_at(span, "parse_error", "expected one expression");
        }
        Ok(self.builder.keep_expression(expression))
    }
}

/// Svelte's error for `error`: where acorn stops, or oxc's error in its own words.
#[cold]
#[must_use]
pub fn javascript_failure(error: SyntaxError) -> Diagnostic {
    error
        .acorn_stops_at
        .map_or_else(|| javascript_error(error.into()), unexpected_token)
}

/// Acorn's error at a token it cannot read.
#[cold]
fn unexpected_token(at: u32) -> Diagnostic {
    svelte_error("js_parse_error", "Unexpected token", Span::new(at, at))
}
