//! Where acorn stops before an arrow it does not take, such as one after a line break.

use oxc_ast::ast::{ArrowFunctionExpression, FormalParameters, TSTypeParameterDeclaration};
use oxc_parser::{Kind, Token};
use oxc_span::{GetSpan, Span};

/// The head of an arrow function, for where acorn stops in it when it takes no arrow there: it
/// reads the head as an expression.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrowHead {
    start: u32,
    is_async: bool,
    type_parameters: Option<TypeParameters>,
    pub(in crate::syntax_error) parameters: Span,
    has_rest: bool,
    returned: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct TypeParameters {
    span: Span,
    /// Where the first one's name ends.
    first: Option<u32>,
    /// Where the last ends, where each is only a name.
    last: Option<u32>,
    /// Where the name before the first constraint ends, where each before is only a name.
    constrained: Option<u32>,
}

/// Where acorn stops before an arrow it does not take, and how it reads the head before it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AcornStop {
    pub(crate) at: u32,
    pub(crate) head: Option<AcornHead>,
}

/// What acorn reads of a part whose end is an arrow's head, which oxc may not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcornHead {
    pub start: u32,
    pub end: u32,
    pub shape: AcornShape,
    /// Whether a comma in the head ends an expression, as in `async <T, U>(a)`.
    pub is_split: bool,
    /// Whether acorn reads it so even where oxc reads the text: `async <T>(a)` as comparisons,
    /// and not as a call.
    pub always: bool,
}

/// What the expression is that an arrow's head ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcornShape {
    /// A sequence whose first expression ends before the comma here.
    Sequence(u32),
    /// The head alone, a call of `async`.
    Call,
    /// The head alone, an expression in parentheses.
    Parenthesized,
    Other,
}

impl ArrowHead {
    /// The head of `arrow` when its `=>` is at `label`, unless acorn fails at the `=>`, as after
    /// `async a`.
    pub(crate) fn before(arrow: &ArrowFunctionExpression<'_>, label: u32) -> Option<Self> {
        let parameters = &arrow.params;
        let bare = (parameters.items.first()).is_some_and(|first| first.span == parameters.span);
        if arrow.r#async && bare {
            return None;
        }
        let head_end = (arrow.return_type.as_ref()).map_or(parameters.span.end, |t| t.span.end);
        if !(head_end..arrow.body.span().start).contains(&label) {
            return None;
        }
        let types = arrow.type_parameters.as_deref();
        let returned = arrow.return_type.as_ref().map(|t| t.span.start);
        let start = (arrow.span.start, arrow.r#async);
        Some(Self::new(start, types, parameters, returned))
    }

    /// The head from its parts: where it starts and whether it is async, and where its return type
    /// starts.
    pub(crate) fn new(
        (start, is_async): (u32, bool),
        type_parameters: Option<&TSTypeParameterDeclaration<'_>>,
        parameters: &FormalParameters<'_>,
        returned: Option<u32>,
    ) -> Self {
        Self {
            start,
            is_async,
            type_parameters: type_parameters.map(TypeParameters::of),
            parameters: parameters.span,
            has_rest: parameters.rest.is_some(),
            returned,
        }
    }

    /// Whether acorn reads the arrow after a line break too: acorn-typescript reads an async one
    /// with type parameters without the rule.
    pub(in crate::syntax_error) const fn is_taken(&self) -> bool {
        self.is_async && self.type_parameters.is_some()
    }

    /// Whether acorn reads the head as nothing but an arrow's, for its rest element.
    pub(crate) const fn is_only_parameters(&self) -> bool {
        self.has_rest && !self.is_async && self.type_parameters.is_none()
    }

    /// The same head after the `async` at `start` that a line break ends, which acorn reads as a
    /// call's callee.
    pub(crate) const fn after_async(self, start: u32) -> Self {
        Self {
            start,
            is_async: true,
            ..self
        }
    }

    /// Where acorn stops in the part of `tokens`, and how it reads the head there unless that is in
    /// brackets, where acorn fails at the stop. See [`Self::stop_in_head`].
    pub(crate) fn stop(
        &self,
        label: u32,
        (tokens, own): (&[Token], &[Token]),
        failed: bool,
    ) -> Option<AcornStop> {
        let stop = self.stop_in_head(label, (tokens, own), failed)?;
        let is_outside = outside_brackets(tokens).any(|(_, token)| token.start() == self.start);
        Some(AcornStop {
            head: stop.head.filter(|_| is_outside),
            ..stop
        })
    }

    /// Where acorn stops in the part of `tokens`, with the `=>` at `label`, unless it fails in the
    /// head, whose tokens are among `own`. With `failed`, it took the arrow and failed in its body.
    fn stop_in_head(
        &self,
        label: u32,
        (tokens, own): (&[Token], &[Token]),
        failed: bool,
    ) -> Option<AcornStop> {
        let parameters = self.parameters;
        let shape = match self.type_parameters {
            None if self.is_async => AcornShape::Call,
            None => AcornShape::Parenthesized,
            Some(_) => AcornShape::Other,
        };
        // A `this` parameter is in no list of the tree.
        let first = own.iter().find(|token| token.start() > parameters.start);
        let is_empty = first.is_some_and(|token| token.kind() == Kind::RParen);
        let has_expression = !(is_empty || self.has_rest);
        let is_operand = self.is_async || has_expression;
        match self.type_parameters {
            // It reads `<T>` before parameters as a type assertion's, and other type parameters,
            // such as `<T,>`, as an expression of their own.
            Some(types) if !(self.is_async || has_expression && types.is_type(own)) => {
                Some(AcornStop {
                    at: parameters.start,
                    head: Some(self.read(types.span.end, tokens, AcornShape::Other)),
                })
            }
            Some(types) if self.is_async => {
                let comma = types.first.and_then(|end| comma_at(own, end));
                let shape = comma.map_or(AcornShape::Other, AcornShape::Sequence);
                let head = |end| AcornHead {
                    always: failed,
                    ..self.read(end, tokens, shape)
                };
                if let Some(end) = types.constrained {
                    // `async < T`, before `extends`.
                    return Some(AcornStop {
                        at: token_at(own, end)?.start(),
                        head: Some(head(end)),
                    });
                }
                // `async < T > (a)`, with a comparison's operands.
                let compares = has_expression && types.are_operands(own);
                // Or a call's type arguments, which are no type parameters with more than a name.
                (compares || (!failed && types.last.is_some())).then(|| AcornStop {
                    at: self.returned.unwrap_or(label),
                    head: compares.then(|| head(parameters.end)),
                })
            }
            _ => Some(AcornStop {
                // In brackets, acorn-typescript reads the return type before it looks for the
                // arrow.
                at: (self.returned)
                    .filter(|_| !(is_operand && in_brackets(tokens, self.start)))
                    .unwrap_or(label),
                // Acorn reads no empty parentheses and no rest element, except as a call's
                // arguments.
                head: is_operand.then(|| self.read(parameters.end, tokens, shape)),
            }),
        }
    }

    /// The part of `tokens` up to the head's `end` as acorn reads it, with the `shape` of the head
    /// when it is alone.
    fn read(&self, end: u32, tokens: &[Token], shape: AcornShape) -> AcornHead {
        let comma = (outside_brackets(tokens).map(|(_, token)| token))
            .take_while(|token| token.start() < self.start)
            .find(|token| token.kind() == Kind::Comma);
        let is_split = matches!(shape, AcornShape::Sequence(_));
        let alone = tokens.first().is_some_and(|t| t.start() == self.start);
        let shape = match (comma, shape) {
            (Some(comma), _) => AcornShape::Sequence(comma.start()),
            (None, AcornShape::Call | AcornShape::Parenthesized) if !alone => AcornShape::Other,
            (None, shape) => shape,
        };
        AcornHead {
            start: self.start,
            end,
            shape,
            is_split,
            always: false,
        }
    }
}

/// The `tokens` outside any bracket, a bracket that opens there included, and their places.
pub(crate) fn outside_brackets(tokens: &[Token]) -> impl Iterator<Item = (usize, &Token)> + Clone {
    let mut depth = 0_u32;
    tokens.iter().enumerate().filter(move |(_, token)| {
        let around = depth;
        match token.kind() {
            Kind::LParen | Kind::LBrack | Kind::LCurly | Kind::TemplateHead => depth += 1,
            Kind::RParen | Kind::RBrack | Kind::RCurly | Kind::TemplateTail => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        around == 0
    })
}

/// Whether `at` is in parentheses or square brackets that open in `tokens`.
fn in_brackets(tokens: &[Token], at: u32) -> bool {
    let before = tokens.iter().take_while(|token| token.start() < at);
    let depth = before.fold(0_i32, |depth, token| match token.kind() {
        Kind::LParen | Kind::LBrack => depth + 1,
        Kind::RParen | Kind::RBrack => depth - 1,
        _ => depth,
    });
    depth > 0
}

impl TypeParameters {
    fn of(declaration: &TSTypeParameterDeclaration<'_>) -> Self {
        let parameters = &declaration.params;
        let more = parameters.iter().find(|it| it.span != it.name.span);
        let first = parameters.first();
        Self {
            span: declaration.span,
            first: first.map(|it| it.name.span.end),
            last: (parameters.last())
                .filter(|_| more.is_none())
                .map(|it| it.span.end),
            constrained: more
                .filter(|it| it.constraint.is_some() && it.span.start == it.name.span.start)
                .map(|it| it.name.span.end),
        }
    }

    /// Whether they are operands of comparisons too: names, with no comma after the last.
    fn are_operands(&self, tokens: &[Token]) -> bool {
        (self.last).is_some_and(|last| comma_at(tokens, last).is_none())
    }

    /// Whether they are a type in angle brackets too: one name, with no comma after it.
    fn is_type(&self, tokens: &[Token]) -> bool {
        self.first == self.last && self.are_operands(tokens)
    }
}

/// The first of `tokens` from `at`.
fn token_at(tokens: &[Token], at: u32) -> Option<&Token> {
    tokens.iter().find(|token| token.start() >= at)
}

/// Where the first of `tokens` from `at` is, if it is a comma.
fn comma_at(tokens: &[Token], at: u32) -> Option<u32> {
    (token_at(tokens, at).filter(|token| token.kind() == Kind::Comma)).map(Token::start)
}
