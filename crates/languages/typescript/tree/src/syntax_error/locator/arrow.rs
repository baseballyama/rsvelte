//! Where acorn stops before an arrow that a line break keeps it from taking.

use oxc_ast::ast::ArrowFunctionExpression;
use oxc_span::GetSpan;

/// What acorn reads of an arrow after a line break where it reads more than oxc.
#[derive(Clone, Copy, Debug)]
pub(in crate::syntax_error) enum Read {
    /// Its typed head, as an expression, which is the arrow's span.
    Head(oxc_span::Span),
    /// All of it: acorn-typescript reads an async arrow with type parameters without the rule.
    Whole,
}

/// Where acorn ends the expression before `arrow`, when its `=>` is `label`: before its type
/// parameters or its return type, or at the `=>`. With it, what acorn reads there that oxc does
/// not.
pub(super) fn stop_before(
    arrow: &ArrowFunctionExpression<'_>,
    label: oxc_span::Span,
) -> Option<(u32, Option<Read>)> {
    let parameters = &arrow.params;
    // acorn fails at the `=>` after `async a` instead of ending the expression before it.
    let bare = (parameters.items.first()).is_some_and(|first| first.span == parameters.span);
    if arrow.r#async && bare {
        return None;
    }
    let head_end = (arrow.return_type.as_ref()).map_or(parameters.span.end, |t| t.span.end);
    if !(head_end..arrow.body.span().start).contains(&label.start) {
        return None;
    }
    let stop = match (&arrow.type_parameters, &arrow.return_type) {
        (Some(_), _) => parameters.span.start,
        (None, Some(returned)) => returned.span.start,
        (None, None) => label.start,
    };
    let typed = (parameters.items.iter()).any(|parameter| parameter.type_annotation.is_some());
    // acorn reads no rest element in a parenthesized expression.
    let read = match &arrow.type_parameters {
        Some(_) if arrow.r#async => Some(Read::Whole),
        Some(_) => Some(Read::Head(arrow.span)),
        None => (typed && parameters.rest.is_none()).then_some(Read::Head(arrow.span)),
    };
    Some((stop, read))
}
