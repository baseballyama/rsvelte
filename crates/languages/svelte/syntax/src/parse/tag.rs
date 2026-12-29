use oxc_allocator::ArenaVec;
use oxc_ast::ast::{
    BindingPattern, Expression, Statement, VariableDeclaration, VariableDeclarationKind,
    VariableDeclarator,
};
use oxc_parser::Kind;
use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;
use rsvelte_typescript_tree::{DeclarationIdentifier, SyntaxError, document_span};

use super::loose::find_matching_bracket;
use super::{ParseResult, Parser};
use crate::syntax_tree::{Range, TemplateNode, TemplateNodeIdentifier, TokenType};

impl<'a> Parser<'a, '_> {
    pub(super) fn tag(&mut self) -> ParseResult<TemplateNodeIdentifier> {
        let start_offset = self.position;
        let inner = super::whitespace::trim_whitespace_start(&self.rest()[1..]);
        if inner.starts_with('#') {
            return self.block();
        }
        if inner.starts_with('@') {
            return self.special_tag(start_offset);
        }
        self.eat_token(TokenType::MustacheOpen, 1);
        self.skip_ws();
        // The declaration takes its `;`, and upstream reads `}` right after it.
        if let Some(declaration) = self.declaration()? {
            self.close_mustache()?;
            let span = Span::new(start_offset as u32, self.position as u32);
            return Ok(self.push_node(TemplateNode::Declaration { declaration, span }));
        }
        let expression = self.expression()?;
        self.close_mustache()?;
        let span = Span::new(start_offset as u32, self.position as u32);
        Ok(self.push_node(TemplateNode::Expression { expression, span }))
    }

    fn declaration(&mut self) -> ParseResult<Option<DeclarationIdentifier>> {
        let rest = self.rest();
        if let Some(word) = leading_word(rest, ["var", "interface", "enum"]) {
            let at = self.position as u32;
            return Self::err_at(
                Span::new(at, at + word.len() as u32),
                "declaration_tag_invalid_type",
                "Declaration tags must be `let` or `const` declarations",
            );
        }
        // `type` names a value too, so upstream parses it and keeps what is an expression.
        let Some(keyword) = leading_word(rest, ["let", "const", "type"]) else {
            return Ok(None);
        };
        let start_offset = self.position as u32;
        let source_type = self.source_type();
        let mark = self.builder.mark();
        let end = self.source_text.len() as u32;
        let read = self
            .builder
            .read_statement_before(start_offset, end, source_type);
        let (statement, next) = match read {
            Ok(read) => read,
            // acorn-typescript reads `type as T` as an expression where oxc expects a type alias.
            Err(_) if keyword == "type" && self.expression_ends_tag(start_offset, mark) => {
                return Ok(None);
            }
            Err(mut error) => {
                if let Some(read) = self.statement_before_stop(start_offset, &mut error) {
                    read?
                } else {
                    let failed = error.reported_at();
                    if let Some(unread) = self.unread_declaration(start_offset, mark, failed) {
                        return Ok(Some(unread));
                    }
                    return Err(self.template_failure(error));
                }
            }
        };
        let declaration = match statement {
            Statement::VariableDeclaration(declaration) => declaration,
            // `{type}` is an expression. Upstream rejects `{let}` as a statement; oxc leaves that
            // reserved word to its checker, which reports it in the expression read instead,
            // before any later error. The loose parser reads what upstream rejects as unread.
            Statement::ExpressionStatement(_) => {
                // Only the word `let` itself, and not a name such as `let$x` it starts.
                let name = &self.source_text[start_offset as usize..];
                if super::identifier::identifier_len(name) == "let".len()
                    && let Some(unread) = self.unread_declaration(start_offset, mark, start_offset)
                {
                    return Ok(Some(unread));
                }
                self.builder.rewind(mark);
                return Ok(None);
            }
            statement => {
                let at = statement.span();
                return Self::err_at(
                    document_span(at),
                    "declaration_tag_invalid_type",
                    "Declaration tags must be `let` or `const` declarations",
                );
            }
        };
        // Upstream looks for the `}` from the declaration's end, so a comment after it is an error.
        let end = declaration.span.end;
        if (self.builder.recorded().end()).is_some_and(|recorded| recorded > end) {
            self.position = end as usize;
            self.close_mustache()?;
        }
        self.javascript_region(start_offset, next);
        Ok(Some(self.builder.keep_declaration(declaration.unbox())))
    }

    /// The statement acorn reads where it stops before the text oxc rejected: it ends there when
    /// a line break lets a semicolon in, and the tag goes on from the stop. Where only acorn reads
    /// it, as `const f = (a: T)` before an arrow, the tag fails there.
    fn statement_before_stop(
        &mut self,
        start: u32,
        error: &mut SyntaxError,
    ) -> Option<ParseResult<(Statement<'a>, u32)>> {
        let stop = error.acorn_stops_at?;
        let source_type = self.source_type();
        let head = self.builder.refused_head();
        if head.is_some_and(|head| !self.is_in_value(start, head.end)) {
            error.acorn_stops_at = None;
            return None;
        }
        let read = (!head.is_some_and(|head| head.always))
            .then(|| (self.builder).read_statement_before(start, stop, source_type))
            .and_then(Result::ok);
        let end = read
            .as_ref()
            .map(|(_, end)| *end)
            .or_else(|| head.map(|head| head.end))?;
        let between = &self.source_text[end as usize..stop as usize];
        if !between.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
            return None;
        }
        Some(read.map_or_else(
            || {
                self.position = end as usize;
                self.skip_ws();
                self.expected_token("}")
            },
            Ok,
        ))
    }

    /// Whether what ends at `end` is in a declarator's value, in the declaration at `start` that
    /// did not parse: after `const f = x, async`, a `<` ends no name.
    fn is_in_value(&mut self, start: u32, end: u32) -> bool {
        let source_type = self.source_type();
        let tokens = self.builder.refused_tokens();
        let of = |kind| {
            let tokens = tokens.clone().take_while(move |&(_, at)| at < end);
            tokens.filter(move |(it, _)| *it == kind).map(|(_, at)| at)
        };
        let mut commas: Vec<_> = of(Kind::Comma).collect();
        let mark = self.builder.mark();
        while let Some(comma) = commas.pop() {
            let read = (self.builder).read_statement_before(start, comma, source_type);
            self.builder.rewind(mark);
            // The statement up to a comma in type arguments does not parse.
            if read.is_ok() {
                return of(Kind::Eq).any(|equals| comma < equals);
            }
        }
        true
    }

    /// The loose parser's declaration for one at `start` that does not parse: upstream's, with
    /// one declarator without a name, up to the tag's `}`. acorn failed at `failed`, keeping the
    /// comments it read before.
    fn unread_declaration(
        &mut self,
        start: u32,
        mark: usize,
        failed: u32,
    ) -> Option<DeclarationIdentifier> {
        if !self.loose() {
            return None;
        }
        let end = find_matching_bracket(self.source_text, start as usize, b'{')?;
        self.builder.rewind_refused(mark, start, failed);
        self.position = end;
        self.token(TokenType::JavaScript(Kind::Undetermined), start as usize);
        let end = end as u32;
        let kind = if self.source_text[start as usize..].starts_with("const") {
            VariableDeclarationKind::Const
        } else {
            VariableDeclarationKind::Let
        };
        let nodes = self.builder.nodes();
        let at = oxc_span::Span::new(end, end);
        let declarator = VariableDeclarator::new(
            at,
            BindingPattern::new_binding_identifier(at, "", &nodes),
            None,
            None,
            false,
            &nodes,
        );
        let declaration = VariableDeclaration::new(
            oxc_span::Span::new(start, end),
            kind,
            ArenaVec::from_value_in(declarator, &nodes),
            false,
            &nodes,
        );
        Some(self.builder.keep_declaration(declaration))
    }

    /// Whether an expression at `start` runs to the tag's `}`, read and then forgotten.
    fn expression_ends_tag(&mut self, start: u32, mark: usize) -> bool {
        self.builder.rewind(mark);
        let end = self.builder.source_text().len() as u32;
        let read = self
            .builder
            .read_expression_before(start, end, self.source_type());
        self.builder.rewind(mark);
        read.is_ok_and(|(_, end)| {
            super::whitespace::trim_whitespace_start(&self.source_text[end as usize..])
                .starts_with('}')
        })
    }

    fn special_tag(&mut self, start_offset: usize) -> ParseResult<TemplateNodeIdentifier> {
        if self.eat_marker('@', "html") {
            self.require_ws()?;
            let expression = self.expression()?;
            self.close_mustache()?;
            let span = Span::new(start_offset as u32, self.position as u32);
            return Ok(self.push_node(TemplateNode::Html { expression, span }));
        }
        if self.eat_marker('@', "render") {
            self.require_ws()?;
            let expression = self.read_expression()?;
            let call = match &expression {
                Expression::CallExpression(_) => true,
                Expression::ChainExpression(chain) => {
                    matches!(
                        chain.expression,
                        oxc_ast::ast::ChainElement::CallExpression(_)
                    )
                }
                _ => false,
            };
            // An editor reads the snippet's name before its call is typed.
            if !call && !self.editor() {
                let at = expression.span();
                return Self::err_at(
                    document_span(at),
                    "render_tag_invalid_expression",
                    "`{@render ...}` tags can only contain call expressions",
                );
            }
            let expression = self.builder.keep_expression(expression);
            self.close_mustache()?;
            let span = Span::new(start_offset as u32, self.position as u32);
            return Ok(self.push_node(TemplateNode::Render { expression, span }));
        }
        if self.eat_marker('@', "const") {
            return self.const_tag(start_offset);
        }
        if self.eat_marker('@', "debug") {
            let list_start = self.component.debug_identifiers.len();
            let read = self.position as u32;
            // Upstream reads the expression from right after `debug`.
            if !super::whitespace::trim_whitespace_start(self.rest()).starts_with('}') {
                let identifiers = match self.read_expression()? {
                    Expression::SequenceExpression(sequence) => sequence.unbox().expressions,
                    expression => ArenaVec::from_value_in(expression, &self.builder.nodes()),
                };
                for identifier in identifiers {
                    if !matches!(identifier, Expression::Identifier(_)) {
                        let at = identifier.span();
                        return Self::err_at(
                            Span::new(at.start, at.start),
                            "debug_tag_invalid_arguments",
                            "{@debug ...} arguments must be identifiers, not arbitrary expressions",
                        );
                    }
                    let identifier = self.builder.keep_expression(identifier);
                    self.component.debug_identifiers.push(identifier);
                }
            }
            self.close_mustache()?;
            let span = Span::new(start_offset as u32, self.position as u32);
            let identifiers = Range::since(&self.component.debug_identifiers, list_start);
            return Ok(self.push_node(TemplateNode::Debug {
                identifiers,
                read,
                span,
            }));
        }
        let at = self.sigil().start_offset + 1;
        Self::err_at(
            Span::new(at, at),
            "expected_tag",
            "Expected 'html', 'render', 'attach', 'const', or 'debug'",
        )
    }

    fn const_tag(&mut self, start_offset: usize) -> ParseResult<TemplateNodeIdentifier> {
        self.require_ws()?;
        let pattern = self.read_pattern()?;
        self.skip_ws();
        if self.peek() != Some(b'=') {
            return self.expected_token("=");
        }
        self.eat_token(TokenType::JavaScript(Kind::Eq), 1);
        self.skip_ws();
        let expression_start = self.position;
        let initializer = self.read_expression()?;
        let at = initializer.span();
        // Upstream allows `a = (b, c)` but not `a = b, c = d`.
        if matches!(initializer, Expression::SequenceExpression(_))
            && !self.source_text[expression_start..at.start as usize].contains('(')
        {
            return Self::err_at(
                document_span(at),
                "const_tag_invalid_expression",
                "{@const ...} must consist of a single variable declaration",
            );
        }
        let declarator_end = self.position as u32;
        self.close_mustache()?;
        let nodes = self.builder.nodes();
        let declarator = VariableDeclarator::new(
            oxc_span::Span::new(pattern.span.start, declarator_end),
            pattern.pattern,
            pattern.type_annotation,
            Some(initializer),
            false,
            &nodes,
        );
        // Upstream's declaration starts at `const`, after the `{@`.
        let declaration = VariableDeclaration::new(
            oxc_span::Span::new(start_offset as u32 + 2, self.position as u32 - 1),
            VariableDeclarationKind::Const,
            ArenaVec::from_value_in(declarator, &nodes),
            false,
            &nodes,
        );
        let declaration = self.builder.keep_assembled_declaration(declaration);
        let span = Span::new(start_offset as u32, self.position as u32);
        Ok(self.push_node(TemplateNode::Const { declaration, span }))
    }
}

/// Upstream's `/(?:…)\b/y`: the one of `words` that `rest` starts with, where a word ends as
/// JavaScript's `\b` ends it, before anything but an ASCII letter, digit or `_`.
fn leading_word<'w, const N: usize>(rest: &str, words: [&'w str; N]) -> Option<&'w str> {
    words.into_iter().find(|word| {
        rest.starts_with(word)
            && !(rest.as_bytes().get(word.len()))
                .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

#[cfg(test)]
mod tests;
