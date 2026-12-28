//! What the locator reads of a class member: its head, its key and its initializer.

use oxc_ast::AstKind;
use oxc_ast::ast::{Expression, MethodDefinition, MethodDefinitionKind, PropertyKey};
use oxc_span::GetSpan;

use super::{Head, Of};

/// Where the head of `method` starts after its decorators, when `label` is in it, before the
/// name, and the method has type parameters and is a plain method, or an accessor where
/// `accessor`.
pub(super) fn generic_head(
    method: &MethodDefinition<'_>,
    label: oxc_span::Span,
    accessor: bool,
) -> Option<u32> {
    let start = (method.decorators.last()).map_or(method.span.start, |last| last.span.end);
    let head = oxc_span::Span::new(start, method.key.span().start);
    let kind = method.kind == MethodDefinitionKind::Method
        || (accessor && method.kind != MethodDefinitionKind::Constructor);
    (kind && method.value.type_parameters.is_some() && head.contains_inclusive(label))
        .then_some(start)
}

/// The key and initializer of `kind`, where it is a class field or accessor.
pub(super) const fn field(
    kind: AstKind<'_>,
) -> Option<(&PropertyKey<'_>, Option<&Expression<'_>>)> {
    match kind {
        AstKind::PropertyDefinition(it) => Some((&it.key, it.value.as_ref())),
        AstKind::AccessorProperty(it) => Some((&it.key, it.value.as_ref())),
        _ => None,
    }
}

/// The initializer of `kind`, where it is a class field or accessor with a public name.
pub(super) fn public_value(kind: AstKind<'_>) -> Option<&Expression<'_>> {
    field(kind).and_then(|(key, value)| value.filter(|_| !key.is_private_identifier()))
}

/// The head of `kind`, where it is a class member with a name or a parameter.
pub(super) fn head(kind: AstKind<'_>) -> Option<Head> {
    let after = |decorators: &[oxc_ast::ast::Decorator<'_>], start: u32| {
        decorators
            .last()
            .map_or(start, |decorator| decorator.span.end)
    };
    let of_field = |key: &PropertyKey<'_>, value: bool, typed: bool| {
        (Of::Field, value && !key.is_private_identifier(), typed)
    };
    let (start, end, (of, initialized, typed)) = match kind {
        AstKind::MethodDefinition(it) => (
            after(&it.decorators, it.span.start),
            it.key.span(),
            (Of::Method, false, false),
        ),
        AstKind::PropertyDefinition(it) => (
            after(&it.decorators, it.span.start),
            it.key.span(),
            of_field(&it.key, it.value.is_some(), it.type_annotation.is_some()),
        ),
        AstKind::AccessorProperty(it) => (
            after(&it.decorators, it.span.start),
            it.key.span(),
            of_field(&it.key, it.value.is_some(), it.type_annotation.is_some()),
        ),
        AstKind::FormalParameter(it) => (
            after(&it.decorators, it.span.start),
            it.pattern.span(),
            (Of::Parameter, false, false),
        ),
        AstKind::ObjectProperty(it) => (
            it.span.start,
            it.key.span(),
            (Of::ObjectProperty, false, false),
        ),
        AstKind::ObjectMethodProperty(it) => (
            it.span.start,
            it.key.span(),
            (Of::ObjectMethod, false, false),
        ),
        _ => return None,
    };
    Some(Head {
        span: oxc_span::Span::new(start, end.start),
        of,
        initialized,
        typed,
    })
}
