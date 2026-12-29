//! An arrow acorn does not take, whose head it reads as an expression that the part goes on from.

use oxc_allocator::{Allocator, ArenaVec};
use oxc_ast::ast::Expression;
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Kind, Parser, Token};
use oxc_span::{SourceType, Span};

use super::{TreeBuilder, parentheses};
use crate::scratch::with_scratch_arena;
use crate::syntax_error::{AcornHead, AcornShape, AcornStop, ArrowHead, outside_brackets};

/// How many tokens that may start an arrow are tried, the last ones before oxc's error: the
/// `async`, the `<` and the `(` of one head.
const STARTS: usize = 3;

impl<'a> TreeBuilder<'a> {
    /// A node of the shape acorn reads the expression at `start` as, which `head` ends and oxc has
    /// no tree for. No host keeps it: the template goes on from the refused arrow, and fails.
    #[cold]
    pub fn expression_before_arrow(
        &mut self,
        start: u32,
        head: AcornHead,
        source_type: SourceType,
    ) -> Expression<'a> {
        let first = match head.shape {
            AcornShape::Sequence(comma) => self.read_expression_before(start, comma, source_type),
            _ => return self.stand_in(start, head),
        };
        let last = self.stand_in(start, head);
        let Ok((first, _)) = first else {
            return last;
        };
        let nodes = self.nodes();
        let expressions = ArenaVec::from_array_in([first, last], &nodes);
        Expression::new_sequence_expression(Span::new(start, head.end), expressions, &nodes)
    }

    fn stand_in(&self, start: u32, head: AcornHead) -> Expression<'a> {
        let nodes = self.nodes();
        let span = match head.shape {
            AcornShape::Parenthesized => Span::new(start + 1, head.end - 1),
            _ => Span::new(start, head.end),
        };
        let value = Expression::new_null_literal(span, &nodes);
        match head.shape {
            AcornShape::Call => {
                let arguments = ArenaVec::new_in(&nodes);
                Expression::new_call_expression(span, value, None, arguments, false, &nodes)
            }
            _ => value,
        }
    }
}

/// Where acorn stops before an arrow it does not take in a part of `text` that oxc cannot read,
/// whose `tokens` it read before it stopped: one after a line break without a body oxc can read,
/// or one whose head oxc cannot read because no arrow may start there.
#[cold]
pub(super) fn stop_before_arrow(
    text: &str,
    tokens: &[Token],
    source_type: SourceType,
) -> Option<AcornStop> {
    // oxc read what comes before the token it stopped at.
    let read = tokens.split_last()?.1;
    let mut starts = [None; STARTS];
    let mut broken = None;
    for (index, token) in outside_brackets(read) {
        match token.kind() {
            Kind::LParen | Kind::LAngle | Kind::Async => {
                starts.rotate_left(1);
                starts[STARTS - 1] = Some(index);
            }
            Kind::Arrow if broken.is_none() && token.is_on_new_line() => broken = Some(index),
            _ => {}
        }
    }
    let mut read_to = 0;
    for index in starts.into_iter().flatten() {
        let (before, start) = (
            index.checked_sub(1).map(|before| &tokens[before]),
            tokens[index],
        );
        let place = Place::of(before, start);
        // An arrow that may stand there is refused after a line break, or after type parameters.
        let may_be_refused =
            !matches!(place, Place::Expression) || broken.is_some() || start.kind() != Kind::LParen;
        // The parentheses of an arrow read already start none.
        if start.start() < read_to || !may_be_refused {
            continue;
        }
        let stop = with_scratch_arena(|allocator| {
            let arrow = read_arrow(allocator, text, start, source_type)?;
            let (label, tokens) = (arrow.label.start(), (tokens, arrow.tokens));
            match place {
                Place::AfterAsync(callee) => Some(Ok(arrow
                    .head
                    .after_async(callee)
                    .stop(label, tokens, false))),
                // Acorn fails at the rest element.
                Place::Operand if arrow.head.is_only_parameters() => Some(Ok(None)),
                Place::Operand => Some(Ok(arrow.head.stop(label, tokens, false))),
                Place::Expression if arrow.fails => Some(Ok(arrow.head.stop(label, tokens, true))),
                Place::Expression => Some(Err(arrow.end)),
            }
        });
        match stop {
            Some(Ok(stop)) => return stop,
            Some(Err(end)) => read_to = end,
            None => {}
        }
    }
    // A parameter without parentheses.
    let broken = broken?;
    let [.., before, parameter] = &tokens[..broken] else {
        return (broken == 1).then(|| AcornStop {
            at: tokens[broken].start(),
            head: None,
        });
    };
    (parameter.kind().is_identifier() && before.kind() != Kind::Async).then(|| AcornStop {
        at: tokens[broken].start(),
        head: None,
    })
}

/// An arrow oxc reads apart from what comes before it.
struct Arrow<'a> {
    head: ArrowHead,
    tokens: &'a [Token],
    label: Token,
    end: u32,
    /// Whether acorn fails in it where it may stand: after a line break, or after type parameters
    /// before a body that does not parse, which acorn-typescript then reads as something else.
    fails: bool,
}

/// The arrow that starts at `start`, also one with a body oxc cannot read.
fn read_arrow<'a>(
    allocator: &'a Allocator,
    text: &'a str,
    start: Token,
    source_type: SourceType,
) -> Option<Arrow<'a>> {
    let parser = || {
        Parser::new(allocator, text, source_type)
            .with_options(parentheses::options())
            .with_config(TokensParserConfig)
    };
    let tokens: &[Token] = match parser().parse_expression_at(start.start()) {
        Ok(read) => {
            let Expression::ArrowFunctionExpression(arrow) = &read.expression else {
                return None;
            };
            let (label, head) = (read.tokens.iter())
                .filter(|token| token.kind() == Kind::Arrow)
                .find_map(|token| Some((*token, ArrowHead::before(arrow, token.start())?)))?;
            return Some(Arrow {
                head,
                label,
                end: arrow.span.end,
                tokens: read.tokens.into_arena_slice(),
                fails: label.is_on_new_line(),
            });
        }
        Err(error) => error.tokens.into_arena_slice(),
    };
    let mut outside = outside_brackets(tokens);
    let label = *outside.find(|(_, token)| token.kind() == Kind::Arrow)?.1;
    // A comma ends the body, so oxc stopped after it.
    let body_fails = outside.all(|(_, token)| token.kind() != Kind::Comma);
    let fails = label.is_on_new_line();
    let is_async = start.kind() == Kind::Async;
    let first = tokens.get(usize::from(is_async))?;
    let types = (first.kind() == Kind::LAngle)
        .then(|| parser().parse_type_parameters_at(first.start()).ok())
        .flatten();
    let types = types.as_ref().and_then(|read| match &read.expression {
        Expression::ArrowFunctionExpression(arrow) => arrow.type_parameters.as_deref(),
        _ => None,
    });
    let after = |at: u32| tokens.iter().find(|token| token.start() >= at);
    let opening = after(types.map_or_else(|| first.start(), |types| types.span.end))?;
    if opening.kind() != Kind::LParen {
        return None;
    }
    let read = parser().parse_parameters_at(opening.start()).ok()?;
    let Expression::ArrowFunctionExpression(arrow) = &read.expression else {
        return None;
    };
    // A call's arguments or an operand in parentheses is no head of a later arrow.
    let returned = match after(arrow.params.span.end)? {
        colon if colon.kind() == Kind::Colon => Some(colon.start()),
        arrow if arrow.start() == label.start() => None,
        _ => return None,
    };
    let start = (start.start(), is_async);
    Some(Arrow {
        head: ArrowHead::new(start, types, &arrow.params, returned),
        label,
        end: label.end(),
        tokens,
        fails: fails || (body_fails && types.is_some()),
    })
}

/// Where an arrow stands.
#[derive(Clone, Copy)]
enum Place {
    /// After the `async` here that a line break ends.
    AfterAsync(u32),
    /// After an operator, where acorn takes no arrow.
    Operand,
    Expression,
}

impl Place {
    /// The place of the arrow whose first token is `first`, `before` which is another.
    fn of(before: Option<&Token>, first: Token) -> Self {
        let Some(before) = before else {
            return Self::Expression;
        };
        let kind = before.kind();
        if kind == Kind::Async && first.is_on_new_line() {
            Self::AfterAsync(before.start())
        } else if kind.is_binary_operator()
            || kind.is_logical_operator()
            || kind.is_unary_operator()
            || kind == Kind::Await
        {
            Self::Operand
        } else {
            Self::Expression
        }
    }
}
