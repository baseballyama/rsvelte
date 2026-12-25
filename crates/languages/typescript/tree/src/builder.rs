use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentTarget, Comment, Expression, FormalParameter,
    FormalParameters, Program, Statement, TSTypeParameterDeclaration, VariableDeclaration,
};
use oxc_ast::builder::DummyAstBuilder;
use oxc_ast_visit::{Visit, VisitMut};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Kind, Parser, Token};
use oxc_span::{GetSpan, SourceType};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::index::IndexVector;
use rsvelte_kernel::source::positions::Span;

mod check;
mod number;
mod parentheses;
mod program;
mod recorded;
pub use program::{Holes, Rejected, WithHoles};
pub use recorded::{Part as RecordedPart, Recorded};

/// No rule unchecked: the list a host starts with.
const NOTHING: &[&str] = &[];

use crate::acorn_grammar::Stop;
use crate::syntax_error::SyntaxError;
use crate::{
    DeclarationIdentifier, ExpressionIdentifier, ParametersIdentifier, PatternIdentifier,
    ProgramIdentifier, Trees, TypeParametersIdentifier,
};

/// What reads a TypeScript part of a host that reads as acorn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeScriptReader {
    /// acorn-typescript, which checks TypeScript's rules as it reads: Svelte's, for a component's
    /// script.
    AcornTypescript,
    /// A compiler that erases the types, so acorn reads only the JavaScript and no TypeScript
    /// rule is checked: a bundler's, before Svelte reads a `.svelte.ts` module.
    Erasing,
}

/// Parses parts of one document into its arena.
pub struct TreeBuilder<'a> {
    allocator: &'a Allocator,
    source_text: &'a str,
    programs: IndexVector<ProgramIdentifier, (Program<'a>, &'a [Token])>,
    expressions: IndexVector<ExpressionIdentifier, Expression<'a>>,
    patterns: IndexVector<PatternIdentifier, FormalParameter<'a>>,
    parameters: IndexVector<ParametersIdentifier, FormalParameters<'a>>,
    declarations: IndexVector<DeclarationIdentifier, VariableDeclaration<'a>>,
    type_parameters: IndexVector<TypeParametersIdentifier, TSTypeParameterDeclaration<'a>>,
    comments: Vec<Comment>,
    recorded: RecordedPart<'a>,
    unchecked: &'static &'static [&'static str],
    unchecked_errors: Vec<SyntaxError>,
    as_acorn: Option<TypeScriptReader>,
    acorn_rejection: Option<Stop>,
    acorn_rejection_outside_programs: Option<Stop>,
    /// Whether the part read now is one the host keeps as text and never gives acorn.
    unread_by_acorn: bool,
    parentheses: Vec<(oxc_span::Span, u8)>,
    non_ecmascript_whitespace: Vec<u32>,
}

/// The tree of a part the builder just read.
#[derive(Clone, Copy)]
enum Part<'b, 'a> {
    Program(&'b Program<'a>),
    Expression(&'b Expression<'a>),
    Statement(&'b Statement<'a>),
}

impl<'a> Part<'_, 'a> {
    fn walk<V: Visit<'a>>(self, visitor: &mut V) {
        match self {
            Self::Program(program) => visitor.visit_program(program),
            Self::Expression(expression) => visitor.visit_expression(expression),
            Self::Statement(statement) => visitor.visit_statement(statement),
        }
    }
}

impl std::fmt::Debug for TreeBuilder<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeBuilder")
            .field("programs", &self.programs.len())
            .field("expressions", &self.expressions.len())
            .finish_non_exhaustive()
    }
}

impl<'a> TreeBuilder<'a> {
    pub(crate) const fn new(allocator: &'a Allocator, source_text: &'a str) -> Self {
        Self {
            allocator,
            source_text,
            programs: IndexVector::new(),
            expressions: IndexVector::new(),
            patterns: IndexVector::new(),
            parameters: IndexVector::new(),
            declarations: IndexVector::new(),
            type_parameters: IndexVector::new(),
            comments: Vec::new(),
            recorded: RecordedPart {
                tokens: &[],
                comments: &[],
                shift: 0,
            },
            unchecked: &NOTHING,
            unchecked_errors: Vec::new(),
            as_acorn: None,
            acorn_rejection: None,
            acorn_rejection_outside_programs: None,
            unread_by_acorn: false,
            parentheses: Vec::new(),
            non_ecmascript_whitespace: Vec::new(),
        }
    }

    /// Lets the parts break the TypeScript grammar rules with these error codes, which oxc checks
    /// and the host's own parser does not.
    pub const fn leave_unchecked(&mut self, codes: &'static &'static [&'static str]) {
        self.unchecked = codes;
    }

    /// Reads the parts as acorn, which the host's compiler parses with, after `typescript` reads a
    /// TypeScript part: lets pass an error where acorn reads the text, and records where acorn
    /// first stops in syntax oxc parses, which [`crate::Tree::acorn_rejection`] and
    /// [`crate::Tree::acorn_rejection_outside_programs`] read.
    pub const fn read_as_acorn(&mut self, typescript: TypeScriptReader) {
        self.as_acorn = Some(typescript);
    }

    /// Reads with `read` a part the host keeps as text and never gives acorn, such as a script's
    /// `generics`: where acorn would stop in it is not recorded.
    pub fn read_unread_by_acorn<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        self.unread_by_acorn = true;
        let read = read(self);
        self.unread_by_acorn = false;
        read
    }

    /// What reads a part of `source_type` before acorn, if it is TypeScript.
    pub(super) fn typescript_reader(&self, source_type: SourceType) -> Option<TypeScriptReader> {
        self.as_acorn.filter(|_| source_type.is_typescript())
    }

    pub(crate) fn finish(self) -> Trees<'a> {
        Trees {
            source_text: self.source_text,
            programs: self.programs,
            expressions: self.expressions,
            patterns: self.patterns,
            parameters: self.parameters,
            declarations: self.declarations,
            type_parameters: self.type_parameters,
            comments: self.comments,
            rare: (self.acorn_rejection.is_some()
                || self.acorn_rejection_outside_programs.is_some()
                || !self.parentheses.is_empty()
                || !self.non_ecmascript_whitespace.is_empty())
            .then(|| {
                let mut parentheses = self.parentheses;
                parentheses.sort_unstable_by_key(|&(span, _)| (span.start, span.end));
                let mut non_ecmascript_whitespace = self.non_ecmascript_whitespace;
                non_ecmascript_whitespace.sort_unstable();
                Box::new(crate::Rare {
                    acorn_rejection: self.acorn_rejection,
                    acorn_rejection_outside_programs: self.acorn_rejection_outside_programs,
                    parentheses,
                    non_ecmascript_whitespace,
                })
            }),
            unchecked: self.unchecked,
            unchecked_errors: (!self.unchecked_errors.is_empty())
                .then(|| Box::new(self.unchecked_errors)),
            as_acorn: self.as_acorn.is_some(),
        }
    }

    /// The document, in the arena.
    #[must_use]
    pub const fn source_text(&self) -> &'a str {
        self.source_text
    }

    /// Builds the nodes a host makes itself, such as the declaration a `{@const}` tag stands for.
    #[must_use]
    pub fn nodes(&self) -> DummyAstBuilder<'a> {
        DummyAstBuilder::new(self.allocator)
    }

    /// The arena, for a host that copies nodes into it or builds them with its own constructors.
    #[must_use]
    pub const fn allocator(&self) -> &'a Allocator {
        self.allocator
    }

    /// The tokens and comments of the part read last, in document order.
    #[must_use]
    pub const fn recorded(&self) -> RecordedPart<'a> {
        self.recorded
    }

    /// Parses the expression that starts at `start` in the document up to `limit`, as if it
    /// ended there, and returns where it ends.
    ///
    /// # Errors
    ///
    /// The first syntax error in the expression.
    pub fn read_expression_before(
        &mut self,
        start: u32,
        limit: u32,
        source_type: SourceType,
    ) -> Result<(Expression<'a>, u32), SyntaxError> {
        let text = &self.source_text[..limit as usize];
        let parsed = Parser::new(self.allocator, text, source_type)
            .with_options(parentheses::options(false))
            .with_config(TokensParserConfig)
            .parse_expression_at(start)
            .map_err(|error| self.fatal(error, (text, start, 0), source_type))?;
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
        // Upstream refuses a sequence as an attribute's value unless parentheses wrap it.
        if let Expression::SequenceExpression(sequence) = &parsed.expression {
            let pairs = (parsed.tokens.iter())
                .take_while(|t| t.kind() == Kind::LParen && t.start() < sequence.span.start)
                .count();
            if pairs > 0 {
                self.record_parentheses(sequence.span, u8::try_from(pairs).unwrap_or(u8::MAX));
            }
        }
        self.comments.extend_from_slice(&parsed.comments);
        self.record(
            parsed.tokens.into_arena_slice(),
            parsed.comments.into_arena_slice(),
            0,
        );
        Ok((parsed.expression, parsed.end))
    }

    /// How many comments the parts read so far have, to [`Self::rewind`] to.
    #[must_use]
    pub const fn mark(&self) -> usize {
        self.comments.len()
    }

    /// Forgets the comments of the parts read after `mark`, for a host that reads a part again.
    pub fn rewind(&mut self, mark: usize) {
        self.comments.truncate(mark);
    }

    /// Parses the statement that starts at `start`, such as the declaration of a `{let a = 1}`
    /// tag, and returns where it ends.
    ///
    /// # Errors
    ///
    /// The first syntax error in the statement.
    pub fn read_statement_at(
        &mut self,
        start: u32,
        source_type: SourceType,
    ) -> Result<(Statement<'a>, u32), SyntaxError> {
        let parsed = Parser::new(self.allocator, self.source_text, source_type)
            .with_options(parentheses::options(false))
            .with_config(TokensParserConfig)
            .parse_statement_at(start)
            .map_err(|error| self.fatal(error, (self.source_text, start, 0), source_type))?;
        let part = Part::Statement(&parsed.statement);
        self.check(
            &parsed.diagnostics,
            (self.source_text, start, 0),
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
        Ok((parsed.statement, parsed.end))
    }

    /// Parses `range` of the document as one binding pattern and its type annotation, such as
    /// `{ a, b }: Item` after an `{#each … as`.
    ///
    /// # Errors
    ///
    /// The first syntax error, or a range that is not one pattern.
    pub fn pattern(
        &mut self,
        range: Span,
        source_type: SourceType,
    ) -> Result<PatternIdentifier, SyntaxError> {
        let pattern = self.read_pattern(range, source_type)?;
        Ok(self.keep_pattern(pattern))
    }

    /// [`Self::pattern`], for a host that takes the pattern apart.
    ///
    /// # Errors
    ///
    /// The first syntax error, or a range that is not one pattern.
    pub fn read_pattern(
        &mut self,
        range: Span,
        source_type: SourceType,
    ) -> Result<FormalParameter<'a>, SyntaxError> {
        let parameters = self.read_parameters(range, source_type)?;
        let mut items = parameters.items.into_iter();
        match (items.next(), items.next(), parameters.rest) {
            (Some(pattern), None, None) => Ok(pattern),
            _ => Err(refused("expected one pattern", range)),
        }
    }

    /// Parses `range` of the document as a parameter list without its parentheses, such as a
    /// snippet's.
    ///
    /// # Errors
    ///
    /// The first syntax error.
    pub fn parameters(
        &mut self,
        range: Span,
        source_type: SourceType,
    ) -> Result<ParametersIdentifier, SyntaxError> {
        let parameters = self.read_parameters(range, source_type)?;
        let identifier = self.parameters.push(parameters);
        Ok(identifier)
    }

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

    /// Where the type that starts at `start` ends, read as upstream reads a type annotation: the
    /// type of `_ as …`, with the document up to `limit` after it, before a `=` or a `,` that would
    /// make it an assignment or a sequence. `None` where that does not read.
    #[must_use]
    pub fn type_end(&self, start: u32, limit: u32, source_type: SourceType) -> Option<u32> {
        const PREFIX: &str = "_ as ";
        let rest = self.source_text.get(start as usize..limit as usize)?;
        crate::scratch::with_scratch_arena(|allocator| {
            let text = allocator.alloc_concat_strs_array([PREFIX, rest]);
            let parsed = Parser::new(allocator, text, source_type)
                .parse_expression_at(0)
                .ok()?;
            let operand = match &parsed.expression {
                Expression::SequenceExpression(sequence) => sequence.expressions.first()?,
                expression => expression,
            };
            let annotation = match operand {
                Expression::TSAsExpression(cast) => &cast.type_annotation,
                Expression::AssignmentExpression(assignment) => match &assignment.left {
                    AssignmentTarget::TSAsExpression(cast) => &cast.type_annotation,
                    _ => return None,
                },
                _ => return None,
            };
            Some(start + annotation.span().end - PREFIX.len() as u32)
        })
    }

    /// Parses `range` of the document as a type parameter list without its angle brackets, such
    /// as a Svelte `<script generics="…">`'s.
    ///
    /// # Errors
    ///
    /// The first syntax error.
    pub fn type_parameters(
        &mut self,
        range: Span,
        source_type: SourceType,
    ) -> Result<TypeParametersIdentifier, SyntaxError> {
        // An arrow's `<T extends …>` would read as a type assertion, so a function expression.
        // The wrapper's own tokens: `function` and `<` first, and `>`, `(`, `)`, `{` and `}` last.
        let (expression, shift) = self.read_wrapped(
            range,
            source_type,
            ("function<", 2),
            (">(){}", 5),
            false,
            ("expected type parameters", |e| {
                matches!(e, Expression::FunctionExpression(_))
            }),
        )?;
        let parameters = match expression {
            Expression::FunctionExpression(function) => function.unbox().type_parameters,
            _ => None,
        };
        let Some(mut parameters) = parameters.map(oxc_allocator::Box::unbox) else {
            return Err(refused("expected type parameters", range));
        };
        Shift(shift).visit_ts_type_parameter_declaration(&mut parameters);
        let identifier = self.type_parameters.push(parameters);
        Ok(identifier)
    }

    /// The parameters of `(…) => 0` around `range`: oxc reads a parameter list only in a function.
    fn read_parameters(
        &mut self,
        range: Span,
        source_type: SourceType,
    ) -> Result<FormalParameters<'a>, SyntaxError> {
        // The wrapper's own tokens: `(` first, and `)`, `=>` and `0` last.
        let (expression, shift) = self.read_wrapped(
            range,
            source_type,
            ("(", 1),
            (")=>0", 3),
            true,
            ("expected a pattern", |e| {
                matches!(e, Expression::ArrowFunctionExpression(_))
            }),
        )?;
        let Expression::ArrowFunctionExpression(arrow) = expression else {
            return Err(refused("expected a pattern", range));
        };
        let mut parameters = arrow.unbox().params.unbox();
        Shift(shift).visit_formal_parameters(&mut parameters);
        Ok(parameters)
    }

    /// Parses `range` between `open` and `close` as one expression, keeping the tokens and
    /// comments of `range` only, and returns it with how far its spans are from the document's.
    /// Each of `open` and `close` comes with the number of tokens it is. An expression that is not
    /// the wrapper's own kind is not one part, whatever its end.
    fn read_wrapped(
        &mut self,
        range: Span,
        source_type: SourceType,
        (open, opening_tokens): (&str, usize),
        (close, closing_tokens): (&str, usize),
        parenthesized: bool,
        (expected, wrapper): (&str, fn(&Expression<'a>) -> bool),
    ) -> Result<(Expression<'a>, u32), SyntaxError> {
        // The wrapped text's opening stands where the bytes before the range are.
        let Some(shift) = range.start_offset.checked_sub(open.len() as u32) else {
            return Err(refused("a part cannot start the document", range));
        };
        let text =
            (self.allocator).alloc_concat_strs_array([open, range.text(self.source_text), close]);
        let mut parsed = Parser::new(self.allocator, text, source_type)
            .with_options(parentheses::options(parenthesized))
            .with_config(TokensParserConfig)
            .parse_expression_at(0)
            .map_err(|error| self.fatal(error, (text, 0, shift), source_type))?;
        if parenthesized {
            let recorded = &mut self.parentheses;
            parentheses::strip(self.allocator, &mut parsed.expression, shift, recorded);
        }
        let part = Part::Expression(&parsed.expression);
        self.check(
            &parsed.diagnostics,
            (text, 0, shift),
            (
                &parsed.tokens,
                parsed.next_token,
                &parsed.irregular_whitespaces,
            ),
            (part, source_type),
        )?;
        if !wrapper(&parsed.expression) {
            return Err(refused(expected, range));
        }
        if parsed.end as usize != text.len() {
            return Err(refused(
                "unexpected token",
                Span::new(parsed.end + shift, range.end_offset),
            ));
        }
        let tokens = parsed.tokens.into_arena_slice();
        let inner = tokens
            .get(opening_tokens..tokens.len().saturating_sub(closing_tokens))
            .unwrap_or(&[]);
        self.comments.extend(parsed.comments.iter().map(|comment| {
            let mut comment = comment.clone();
            Shift(shift).visit_span(&mut comment.span);
            comment.attached_to += shift;
            comment
        }));
        self.record(inner, parsed.comments.into_arena_slice(), shift);
        Ok((parsed.expression, shift))
    }

    /// A parameter list read so far, for a host that checks its shape before the tree is done.
    #[must_use]
    pub fn get_parameters(&self, identifier: ParametersIdentifier) -> &FormalParameters<'a> {
        &self.parameters[identifier]
    }

    /// An expression kept so far, for a host that checks its shape before the tree is done.
    #[must_use]
    pub fn get_expression(&self, identifier: ExpressionIdentifier) -> &Expression<'a> {
        &self.expressions[identifier]
    }

    pub fn keep_expression(&mut self, expression: Expression<'a>) -> ExpressionIdentifier {
        self.expressions.push(expression)
    }

    /// Keeps a program built in [`TreeBuilder::nodes`]'s arena, such as one a compiler writes.
    pub fn keep_program(&mut self, program: Program<'a>) -> ProgramIdentifier {
        self.push_program(program, &[])
    }

    /// Keeps a program with the tokens oxc read in it.
    fn push_program(&mut self, program: Program<'a>, tokens: &'a [Token]) -> ProgramIdentifier {
        self.programs.push((program, tokens))
    }

    /// Keeps a parameter list built in [`TreeBuilder::nodes`]'s arena, such as aliases a compiler
    /// writes.
    pub fn keep_parameters(&mut self, parameters: FormalParameters<'a>) -> ParametersIdentifier {
        self.parameters.push(parameters)
    }

    pub fn keep_pattern(&mut self, pattern: FormalParameter<'a>) -> PatternIdentifier {
        self.patterns.push(pattern)
    }

    pub fn keep_declaration(
        &mut self,
        declaration: VariableDeclaration<'a>,
    ) -> DeclarationIdentifier {
        self.declarations.push(declaration)
    }

    /// Keeps `tokens` and `comments`, `shift` bytes later, as the part read last.
    const fn record(&mut self, tokens: &'a [Token], comments: &'a [Comment], shift: u32) {
        self.recorded = RecordedPart {
            tokens,
            comments,
            shift,
        };
    }
}

/// A part that oxc read but that is not the one the host asked for, which acorn would not say.
#[cold]
fn refused(message: &str, span: Span) -> SyntaxError {
    SyntaxError {
        diagnostic: Diagnostic::error("parse_error", message, span),
        acorn_stops_at: None,
        typescript_code: None,
        redeclared_at: None,
        typescript_eslint_at: None,
    }
}

/// Moves every span of a tree parsed from wrapped text to where its text is in the document.
struct Shift(u32);

impl VisitMut<'_> for Shift {
    fn visit_span(&mut self, it: &mut oxc_span::Span) {
        it.start += self.0;
        it.end += self.0;
    }
}
