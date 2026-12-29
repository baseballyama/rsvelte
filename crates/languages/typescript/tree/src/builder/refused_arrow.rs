//! An arrow acorn does not take, whose head it reads as an expression that the part goes on from.

use oxc_ast::ast::{Expression, Statement};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Kind, Parser, PartError, Token};
use oxc_span::SourceType;

use super::number::Reading;
use super::{Part, TreeBuilder, parentheses};
use crate::scratch::with_scratch_arena;
use crate::syntax_error::{AcornStop, ArrowHead, ReadHead, SyntaxError, arrow_head};

/// How many tokens that may start an arrow are tried, the last ones before oxc's error: the
/// `async`, the `<` and the `(` of one head.
const STARTS: usize = 3;

impl<'a> TreeBuilder<'a> {
    /// Reads the expression at `start` again, up to where acorn stops for `error`.
    #[cold]
    pub fn read_expression_before_stop(
        &mut self,
        start: u32,
        error: &SyntaxError,
        source_type: SourceType,
    ) -> Option<Expression<'a>> {
        self.read_before_stop(error, |builder, stop| {
            let read = builder.read_expression_before(start, stop, source_type);
            read.ok().map(|(expression, _)| expression)
        })
    }

    /// Reads the statement at `start` again, up to where acorn stops for `error`, and returns
    /// where it ends.
    #[cold]
    pub fn read_statement_before_stop(
        &mut self,
        start: u32,
        error: &SyntaxError,
        source_type: SourceType,
    ) -> Option<(Statement<'a>, u32)> {
        self.read_before_stop(error, |builder, stop| {
            let read = builder.read_statement_before(start, stop, source_type);
            read.ok()
        })
    }

    /// What `read` reads up to where acorn stops for `error`, with the head there as acorn reads
    /// it. No host keeps such a part: it goes on from the stop, at the refused arrow.
    fn read_before_stop<T>(
        &mut self,
        error: &SyntaxError,
        read: impl Fn(&mut Self, u32) -> Option<T>,
    ) -> Option<T> {
        let stop = error.acorn_stops_at?;
        let head = error.acorn_head.as_deref();
        if !head.is_some_and(ReadHead::is_always)
            && let Some(part) = read(self, stop)
        {
            return Some(part);
        }
        let source_text = self.source_text;
        self.source_text = (self.allocator).alloc_str(&head?.written(source_text, stop));
        let part = read(self, stop);
        self.source_text = source_text;
        part
    }
}

/// Where acorn stops before an arrow it does not take in a part of `text` that oxc cannot read,
/// whose `tokens` it read before it stopped: one after a line break without a body oxc can read,
/// or one whose head oxc cannot read because no arrow may start there.
#[cold]
pub(super) fn stop_before_arrow(
    text: &str,
    tokens: &[Token],
    (reading, source_type): (Reading, SourceType),
) -> Option<AcornStop> {
    let outside = outside_brackets(tokens);
    let broken = (outside.iter())
        .map(|&index| &tokens[index])
        .find(|token| token.kind() == Kind::Arrow && token.is_on_new_line());
    let stop = (broken.and_then(|arrow| stop_in_part(text, arrow, (reading, source_type))))
        .or_else(|| stop_in_head(text, (tokens, &outside), source_type))?;
    // acorn stops there only where it reads what comes before.
    let reads = |before: &str| with_part(before, (reading, source_type), |_, _| stop).ok();
    let before = &text[..stop.at as usize];
    let Some(head) = stop.head else {
        return reads(before);
    };
    let as_written = if head.is_always() {
        None
    } else {
        reads(before)
    };
    as_written.or_else(|| reads(&head.written(text, stop.at)))
}

/// The places in `tokens` of those outside any bracket.
fn outside_brackets(tokens: &[Token]) -> Vec<usize> {
    let mut depth = 0_u32;
    (tokens.iter().enumerate())
        .filter(|(_, token)| {
            let around = depth;
            match token.kind() {
                Kind::LParen | Kind::LBrack | Kind::LCurly => depth += 1,
                Kind::RParen | Kind::RBrack | Kind::RCurly => depth = depth.saturating_sub(1),
                _ => {}
            }
            around == 0
        })
        .map(|(index, _)| index)
        .collect()
}

/// `text` up to `arrow`, with a body: acorn reads none after an arrow it does not take.
fn with_body(text: &str, arrow: Token) -> String {
    [&text[..arrow.end() as usize], " 0"].concat()
}

/// The first arrow outside any bracket in a part oxc cannot read, and whether oxc stopped in its
/// body, which a comma ends.
type Unread = Option<(Token, bool)>;

/// What `take` makes of the part of `text` that `reading` reads and of its tokens.
fn with_part<T>(
    text: &str,
    (reading, source_type): (Reading, SourceType),
    take: impl FnOnce(Part<'_, '_>, &[Token]) -> T,
) -> Result<T, Unread> {
    with_scratch_arena(|allocator| {
        let parser = Parser::new(allocator, text, source_type)
            .with_options(parentheses::options())
            .with_config(TokensParserConfig);
        let arrow = |error: PartError<'_>| {
            let outside = outside_brackets(&error.tokens);
            let mut read = outside.iter().map(|&index| error.tokens[index]);
            let arrow = read.find(|token| token.kind() == Kind::Arrow)?;
            Some((arrow, read.all(|token| token.kind() != Kind::Comma)))
        };
        match reading {
            Reading::Expression(start) => {
                let read = parser.parse_expression_at(start).map_err(arrow)?;
                Ok(take(Part::Expression(&read.expression), &read.tokens))
            }
            Reading::Statement(start) => {
                let read = parser.parse_statement_at(start).map_err(arrow)?;
                Ok(take(Part::Statement(&read.statement), &read.tokens))
            }
            Reading::Program(_) => Err(None),
        }
    })
}

/// Where acorn stops before `arrow` in the part of `text`.
fn stop_in_part(
    text: &str,
    arrow: &Token,
    (reading, source_type): (Reading, SourceType),
) -> Option<AcornStop> {
    let text = with_body(text, *arrow);
    let stop = with_part(&text, (reading, source_type), |part, tokens| {
        let head = arrow_head(arrow.start(), |locator| part.walk(locator))?;
        Some(head.stop(arrow.start(), tokens, true))
    });
    stop.ok().flatten()
}

/// Where acorn stops in an arrow of `text` whose head oxc stopped in, after an operator that
/// takes no arrow or an `async` a line break ends, from the part's `tokens` and the places of those
/// `outside` any bracket.
fn stop_in_head(
    text: &str,
    (tokens, outside): (&[Token], &[usize]),
    source_type: SourceType,
) -> Option<AcornStop> {
    let starts: Vec<usize> = (outside.iter().copied())
        .filter(|&index| {
            matches!(
                tokens[index].kind(),
                Kind::LParen | Kind::LAngle | Kind::Async
            )
        })
        .collect();
    let mut read_to = 0;
    for &index in &starts[starts.len().saturating_sub(STARTS)..] {
        let start = tokens[index].start();
        // The parentheses of an arrow read already start none.
        if start < read_to {
            continue;
        }
        let before = index.checked_sub(1).map(|before| tokens[before].kind());
        let after_async = before == Some(Kind::Async) && tokens[index].is_on_new_line();
        let place = if after_async {
            Place::AfterAsync
        } else if before.is_some_and(takes_operand) {
            Place::Operand
        } else {
            Place::Expression
        };
        let read = |text: &str, body_fails: bool| {
            let part = (Reading::Expression(start), source_type);
            with_part(text, part, |part, tokens| {
                read_arrow(part, tokens, (place, body_fails))
            })
        };
        let arrow = read(text, false).or_else(|unread| {
            let (arrow, body_fails) = unread.ok_or(None)?;
            read(&with_body(text, arrow), body_fails)
        });
        match arrow.ok().flatten() {
            Some((_, Some(stop))) => return Some(stop),
            Some((end, None)) => read_to = end,
            None => {}
        }
    }
    None
}

/// Where the arrow that is all of `part` ends, and where acorn stops in it if it does not take it:
/// where no arrow may stand in its `place`, after a line break, or where its body fails after type
/// parameters, which acorn-typescript then reads as something else.
fn read_arrow(
    part: Part<'_, '_>,
    tokens: &[Token],
    (place, body_fails): (Place, bool),
) -> Option<(u32, Option<AcornStop>)> {
    let Part::Expression(Expression::ArrowFunctionExpression(arrow)) = part else {
        return None;
    };
    let (label, head) = (tokens.iter())
        .filter(|token| token.kind() == Kind::Arrow)
        .find_map(|token| Some((token, ArrowHead::before(arrow, token.start())?)))?;
    let fails = label.is_on_new_line() || (body_fails && arrow.type_parameters.is_some());
    let label = label.start();
    let stop = match place {
        Place::AfterAsync => Some(head.after_async().stop(label, tokens, false)),
        Place::Operand => Some(head.stop(label, tokens, false)),
        Place::Expression => fails.then(|| head.stop(label, tokens, true)),
    };
    Some((arrow.span.end, stop))
}

/// Where an arrow stands.
#[derive(Clone, Copy)]
enum Place {
    /// After an `async` that a line break ends.
    AfterAsync,
    /// After an operator, where acorn takes no arrow.
    Operand,
    Expression,
}

/// Whether what follows `kind` is an operand, where acorn takes no arrow.
const fn takes_operand(kind: Kind) -> bool {
    kind.is_binary_operator()
        || kind.is_logical_operator()
        || kind.is_unary_operator()
        || matches!(kind, Kind::Await)
}
