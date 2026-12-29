//! Where acorn stops before an arrow it does not take, such as one after a line break.

use oxc_ast::ast::{ArrowFunctionExpression, TSTypeParameterDeclaration};
use oxc_parser::{Kind, Token};
use oxc_span::{GetSpan, Span};

/// The head of an arrow function, for where acorn stops in it when it takes no arrow there: it
/// reads the head as an expression.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrowHead {
    is_async: bool,
    type_parameters: Option<TypeParameters>,
    pub(in crate::syntax_error) parameters: Span,
    has_rest: bool,
    returned: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct TypeParameters {
    span: Span,
    /// The end of the only one, when it is a lone name, such as `T` in `<T>` or `<T,>`.
    lone_name: Option<u32>,
}

/// Where acorn stops before an arrow it does not take, and how it reads the head before it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AcornStop {
    pub(crate) at: u32,
    pub(crate) head: Option<ReadHead>,
}

/// How acorn reads an arrow's head as an expression where oxc does not.
#[derive(Clone, Copy, Debug)]
pub struct ReadHead {
    /// What stands for a value: the inside of the parameters' parentheses, such as `a: T`, or
    /// type parameters such as `<T,>`.
    value: Option<Span>,
    /// The type parameters of an async head, whose angle brackets acorn reads as comparisons.
    compared: Option<Span>,
    /// Whether acorn reads it so even where oxc reads the head, as a call.
    always: bool,
}

impl ReadHead {
    pub(crate) const fn is_always(&self) -> bool {
        self.always
    }

    /// `text` up to `stop`, with the head as an expression of the same shape and length that oxc
    /// reads: a number for the value, and `*` for a comparison.
    pub(crate) fn written(&self, text: &str, stop: u32) -> String {
        let mut written = text.as_bytes()[..stop as usize].to_vec();
        if let Some(value) = self.value {
            written[value.start as usize..value.end as usize].fill(b'1');
        }
        if let Some(compared) = self.compared {
            written[compared.start as usize] = b'*';
            written[compared.end as usize - 1] = b'*';
        }
        String::from_utf8(written).unwrap_or_default()
    }

    /// The same head in a text `shift` bytes later.
    pub(crate) fn shifted(self, shift: u32) -> Self {
        let later = |span: Span| Span::new(span.start + shift, span.end + shift);
        Self {
            value: self.value.map(later),
            compared: self.compared.map(later),
            ..self
        }
    }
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
        (head_end..arrow.body.span().start)
            .contains(&label)
            .then(|| Self {
                is_async: arrow.r#async,
                type_parameters: arrow.type_parameters.as_deref().map(TypeParameters::of),
                parameters: parameters.span,
                has_rest: parameters.rest.is_some(),
                returned: arrow.return_type.as_ref().map(|t| t.span.start),
            })
    }

    /// Whether acorn reads the arrow after a line break too: acorn-typescript reads an async one
    /// with type parameters without the rule.
    pub(in crate::syntax_error) const fn is_taken(&self) -> bool {
        self.is_async && self.type_parameters.is_some()
    }

    /// The same head after an `async` that a line break ends, which acorn reads as a call's callee.
    pub(crate) const fn after_async(self) -> Self {
        Self {
            is_async: true,
            ..self
        }
    }

    /// Where acorn stops, with the `=>` at `label` and the part's `tokens`; with `failed`, after it
    /// took the arrow and failed in its body. It reads `<T>` before parameters as a type
    /// assertion's, and other type parameters, such as `<T,>`, as an expression of their own.
    pub(crate) fn stop(&self, label: u32, tokens: &[Token], failed: bool) -> AcornStop {
        let first = (tokens.iter()).find(|token| token.start() > self.parameters.start);
        let is_empty = first.is_some_and(|token| token.kind() == Kind::RParen);
        // acorn reads no empty parentheses and no rest element, except as a call's arguments.
        let is_expression = self.is_async || !(is_empty || self.has_rest);
        let apart = (self.type_parameters)
            .filter(|types| !(self.is_async || is_expression && types.is_type(tokens)));
        if let Some(types) = apart {
            return AcornStop {
                at: self.parameters.start,
                head: Some(ReadHead {
                    value: Some(types.span),
                    compared: None,
                    always: false,
                }),
            };
        }
        let Span { start, end, .. } = self.parameters;
        let compared = self.type_parameters.filter(|_| self.is_async);
        // In brackets, acorn-typescript reads the return type before it looks for the arrow.
        AcornStop {
            at: self
                .returned
                .filter(|_| !(is_expression && in_brackets(tokens, start)))
                .unwrap_or(label),
            head: is_expression.then(|| ReadHead {
                value: (!is_empty && !self.has_rest && start + 2 < end)
                    .then(|| Span::new(start + 1, end - 1)),
                compared: compared.map(|types| types.span),
                always: failed && self.is_taken(),
            }),
        }
    }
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
        let lone_name = match declaration.params.as_slice() {
            [only] if only.span == only.name.span => Some(only.span.end),
            _ => None,
        };
        Self {
            span: declaration.span,
            lone_name,
        }
    }

    /// Whether they read as a type assertion's type too, which has no comma after it.
    fn is_type(&self, tokens: &[Token]) -> bool {
        self.lone_name.is_some_and(|end| {
            let next = tokens.iter().find(|token| token.start() >= end);
            next.is_some_and(|token| token.kind() != Kind::Comma)
        })
    }
}
