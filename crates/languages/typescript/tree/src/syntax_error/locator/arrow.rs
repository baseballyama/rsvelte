//! Where acorn stops before an arrow that a line break keeps it from taking.

use oxc_ast::ast::ArrowFunctionExpression;
use oxc_span::GetSpan;

/// Where acorn ends the expression before `arrow`, when its `=>` is `label`: before its type
/// parameters or its return type, or at the `=>`. With it, whether acorn reads the head before
/// that as an expression though it has types, which oxc does not.
pub(super) fn stop_before(
    arrow: &ArrowFunctionExpression<'_>,
    label: oxc_span::Span,
) -> Option<(u32, bool)> {
    let parameters = &arrow.params;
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
    let read = arrow.type_parameters.is_some() || (typed && parameters.rest.is_none());
    Some((stop, read))
}
