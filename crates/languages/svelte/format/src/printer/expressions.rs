//! Template expressions and statements, each formatted from the text the plugin gives Prettier.

use oxc_ast::ast::{Expression, TSType};
use oxc_formatter::HostSequence;
use oxc_formatter_core::FormatElement;
use oxc_parser::Kind;
use rsvelte_document_printer::{Embedding, write};
use rsvelte_kernel::source::tokens::{Token, TokenKind};
use rsvelte_typescript_tree::{
    DeclarationIdentifier, ExpressionIdentifier, document_span, node_span,
};

use super::javascript::{Adjust, LeadingSlash, Part, trim_semicolon};
use super::{Printer, R, Span, TokenType, Unsupported};
use crate::options::EmbeddedLanguageFormatting;

/// Which comments around a template expression the output keeps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Comments {
    /// Those the plugin's `getText` takes: the ones before it.
    AsThePlugin,
    /// None: one the printer would lose is refused.
    Refused,
}

impl<'x> Printer<'_, '_, 'x> {
    /// `{@html …}` and `{@render …}`.
    pub(super) fn tag(&mut self, open: &'static str, expression: ExpressionIdentifier) -> R<()> {
        let e = self.expression(expression, false, false)?;
        write::lit(&mut self.out, open);
        self.out.write_element(e);
        write::lit(&mut self.out, "}");
        Ok(())
    }

    /// An embedded expression (`printJS`), optionally forced onto one line or into single quotes.
    pub(super) fn expression(
        &mut self,
        e: ExpressionIdentifier,
        single_line: bool,
        single_quote: bool,
    ) -> R<FormatElement<'x>> {
        self.expression_with(e, single_line, single_quote, false, Comments::AsThePlugin)
    }

    /// A `{…}` in the markup, where Svelte reads a leading `/` as a block's closing tag.
    pub(super) fn markup_expression(&mut self, e: ExpressionIdentifier) -> R<FormatElement<'x>> {
        let adjust = Adjust {
            leading_slash: LeadingSlash::ClosesBlock,
            ..Adjust::default()
        };
        self.adjusted_expression(e, adjust, false, Comments::AsThePlugin)
    }

    /// The plugin parses each expression wrapped as `(expression\n)`, and Prettier then keeps the
    /// parentheses around an assignment or a sequence at the root; `bind:` removes them from a
    /// sequence (`removeParentheses`).
    /// With `embeddedLanguageFormatting: "off"`, Prettier does not call the plugin's `embed`, and
    /// its printer knows only a name and a literal (`JSON.stringify(value)`); anything else throws.
    fn unformatted_expression(&mut self, e: ExpressionIdentifier) -> R<FormatElement<'x>> {
        let e = self.c.javascript.get_expression(e);
        let span = node_span(e);
        let raw = span.text(self.source_text);
        let text = match e {
            Expression::Identifier(identifier) => identifier.name.as_str().to_owned(),
            Expression::BooleanLiteral(_) | Expression::NullLiteral(_) => raw.to_owned(),
            // Written the way `JSON.stringify` writes the value, which prints a double of up to 15
            // digits as written.
            Expression::NumericLiteral(_)
                if raw == "0"
                    || (!raw.starts_with('0')
                        && raw.len() <= 15
                        && raw.bytes().all(|b| b.is_ascii_digit())) =>
            {
                raw.to_owned()
            }
            Expression::StringLiteral(_)
                if !raw[1..raw.len() - 1].contains(|c: char| c == '\\' || c == '"' || c < ' ') =>
            {
                format!("\"{}\"", &raw[1..raw.len() - 1])
            }
            _ => {
                return Err(Unsupported::at(
                    "an expression that `embeddedLanguageFormatting: off` cannot print",
                    span,
                ));
            }
        };
        Ok(write::layout(&mut self.out, |f| write::text(f, &text)))
    }

    /// The plugin throws, or drops code, for this construct when `embed` does not run.
    pub(super) fn refuse_unembedded(&self, span: Span) -> R<()> {
        if self.options.embedded_language_formatting == EmbeddedLanguageFormatting::Off {
            return Err(Unsupported::at(
                "this construct with `embeddedLanguageFormatting: off`",
                span,
            ));
        }
        Ok(())
    }

    pub(super) fn expression_with(
        &mut self,
        e: ExpressionIdentifier,
        single_line: bool,
        single_quote: bool,
        bare_sequence: bool,
        comments: Comments,
    ) -> R<FormatElement<'x>> {
        let adjust = Adjust {
            single_quote,
            single_line,
            ..Adjust::default()
        };
        self.adjusted_expression(e, adjust, bare_sequence, comments)
    }

    fn adjusted_expression(
        &mut self,
        e: ExpressionIdentifier,
        adjust: Adjust,
        bare_sequence: bool,
        comments: Comments,
    ) -> R<FormatElement<'x>> {
        if self.options.embedded_language_formatting == EmbeddedLanguageFormatting::Off {
            return self.unformatted_expression(e);
        }
        let expression = self.c.javascript.get_expression(e);
        let sequence = bare_sequence && matches!(expression, Expression::SequenceExpression(_));
        let written = node_span(expression);
        let keeps_parentheses = sequence
            && comments == Comments::AsThePlugin
            && self.sequence_keeps_parentheses(written)?;
        let span = if comments == Comments::AsThePlugin {
            self.with_leading_comments(written)
        } else {
            written
        };
        let adjust = Adjust {
            remove_parentheses: sequence && !keeps_parentheses,
            ..adjust
        };
        let e = self.embed_expression(span, expression, adjust)?;
        // The plugin parses `(a = b\n)`, and Prettier keeps those parentheses; oxc keeps them
        // around a sequence only.
        Ok(
            if matches!(expression, Expression::AssignmentExpression(_)) {
                self.in_parentheses(e)
            } else {
                e
            },
        )
    }

    /// Whether the plugin's `removeParentheses` keeps a bare sequence's parentheses, by the
    /// comments before it: it keeps them after a block comment on one line, and after a lone one
    /// that ends on the sequence's line, and removes them after a lone other comment. After
    /// another comment, it removes only the closing one.
    fn sequence_keeps_parentheses(&self, expression: Span) -> R<bool> {
        let mut comments = (self
            .c
            .tokens
            .until_offset(expression.start_offset)
            .iter()
            .rev())
        .take_while(|t| t.kind.is_trivia())
        .filter(|t| t.kind == TokenType::JavaScriptComment);
        let Some(mut first) = comments.next() else {
            return Ok(false);
        };
        let mut lone = true;
        for earlier in comments {
            first = earlier;
            lone = false;
        }
        let text = first.span.text(self.source_text);
        let block = text.starts_with("/*");
        if block && !text.contains(['\n', '\r']) {
            return Ok(true);
        }
        if !lone {
            return Err(Unsupported::at(
                "comments before a `bind:` sequence the plugin leaves unbalanced",
                first.span,
            ));
        }
        let between = Span::new(first.span.end_offset, expression.start_offset);
        Ok(block && !between.text(self.source_text).contains(['\n', '\r']))
    }

    /// The plugin's `getText` of a template expression: from its first leading comment to its
    /// end. The comments after it, and those outside its parentheses, which Svelte attaches to no
    /// node, are in no text the plugin prints: it deletes them, so they are refused.
    fn with_leading_comments(&mut self, expression: Span) -> Span {
        if self.comments.is_empty() {
            return expression;
        }
        let c = self.c;
        let comment = |t: &&Token<TokenType>| t.kind == TokenType::JavaScriptComment;
        let mut before = (c.tokens.until_offset(expression.start_offset).iter().rev())
            .take_while(|t| t.kind.is_trivia() || t.kind == TokenType::JavaScript(Kind::LParen))
            .peekable();
        let mut first = expression.start_offset;
        while let Some(t) = before.next_if(|t| t.kind.is_trivia()) {
            if t.kind == TokenType::JavaScriptComment {
                first = t.span.start_offset;
            }
        }
        let outside = before.filter(comment).map(|t| {
            (
                t.span,
                "a comment outside a template expression's parentheses, which the plugin deletes",
            )
        });
        self.embedder.dropped.extend(outside);
        let trailing = (c.tokens.from_offset(expression.end_offset).iter())
            .take_while(|t| t.kind.is_trivia() || t.kind == TokenType::JavaScript(Kind::RParen))
            .filter(comment)
            .map(|t| {
                (
                    t.span,
                    "a comment after a template expression, which the plugin deletes",
                )
            });
        self.embedder.dropped.extend(trailing);
        Span::new(first, expression.end_offset)
    }

    /// The source of `e`.
    pub(super) fn javascript_span(&self, e: ExpressionIdentifier) -> Span {
        node_span(self.c.javascript.get_expression(e))
    }

    /// `{@const a = b}`'s declarator, which the plugin formats as the expression `a = b`.
    pub(super) fn const_tag(&mut self, declaration: DeclarationIdentifier) -> R<FormatElement<'x>> {
        let declaration = self.c.javascript.get_declaration(declaration);
        let [declarator] = declaration.declarations.as_slice() else {
            return Err(Unsupported::at(
                "a {@const} with other than one declarator",
                document_span(declaration.span),
            ));
        };
        let span = document_span(declarator.span);
        // `(a: T = b)` is no expression: the plugin's parse fails and it prints the source.
        if declarator.type_annotation.is_some() {
            let source = span.text(self.source_text);
            return Ok(write::layout(&mut self.out, |f| write::text(f, source)));
        }
        self.embed(span, Part::Expression, Adjust::default())
    }

    /// A statement in the template (`{let a = 1}`), without the `;` it ends with, as the plugin
    /// trims it.
    pub(super) fn template_statement(
        &mut self,
        statement: DeclarationIdentifier,
    ) -> R<FormatElement<'x>> {
        let statement = self.c.javascript.get_declaration(statement);
        let span = document_span(statement.span);
        let text = span.text(self.source_text);
        let mut ir = self.format_javascript(
            text,
            None,
            span,
            (Part::Statement, HostSequence::Code),
            false,
        )?;
        let last = statement.declarations.last();
        let annotation = last.and_then(|it| it.type_annotation.as_deref());
        let grouped = annotation.is_some_and(|it| ends_in_brackets(&it.type_annotation));
        trim_semicolon(&mut ir, grouped);
        Ok(Embedding::kept(ir))
    }
}

/// Whether `ty` ends in a type between brackets, all of which Prettier prints as one group and oxc
/// as a group between two tokens.
fn ends_in_brackets(ty: &TSType<'_>) -> bool {
    match ty {
        TSType::TSTypeLiteral(_) | TSType::TSMappedType(_) | TSType::TSTupleType(_) => true,
        TSType::TSTypeOperatorType(it) => ends_in_brackets(&it.type_annotation),
        TSType::TSParenthesizedType(it) => ends_in_brackets(&it.type_annotation),
        _ => false,
    }
}
