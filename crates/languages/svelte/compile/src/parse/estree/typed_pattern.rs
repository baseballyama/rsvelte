//! A destructuring pattern svelte's `read_pattern` read and gave a type.

use oxc_ast::ast::{BindingPattern, TSTypeAnnotation};
use oxc_estree::{Concat2, ESTree, JsonSafeString, Serializer, StructSerializer};
use oxc_span::{GetSpan, Span};

/// The pattern with its type, which ends it. svelte starts the type where the pattern ended,
/// before the space ahead of the `:`.
pub(in crate::parse) struct TypedPattern<'a, 'b> {
    pub pattern: &'b BindingPattern<'a>,
    pub annotation: &'b TSTypeAnnotation<'a>,
}

impl GetSpan for TypedPattern<'_, '_> {
    fn span(&self) -> Span {
        Span::new(self.pattern.span().start, self.annotation.span.end)
    }
}

impl ESTree for TypedPattern<'_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) {
        let mut state = serializer.serialize_struct();
        match self.pattern {
            BindingPattern::ObjectPattern(object) => {
                state.serialize_field("type", &JsonSafeString("ObjectPattern"));
                state.serialize_field("properties", &Concat2(&object.properties, &object.rest));
            }
            BindingPattern::ArrayPattern(array) => {
                state.serialize_field("type", &JsonSafeString("ArrayPattern"));
                state.serialize_field("elements", &Concat2(&array.elements, &array.rest));
            }
            _ => unreachable!("a pattern of a block with a type destructures or is a name"),
        }
        state.serialize_field("typeAnnotation", &Annotation(self));
        state.serialize_span(self.span());
        state.end();
    }
}

struct Annotation<'a, 'b, 'c>(&'c TypedPattern<'a, 'b>);

impl ESTree for Annotation<'_, '_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) {
        let TypedPattern {
            pattern,
            annotation,
        } = self.0;
        let mut state = serializer.serialize_struct();
        state.serialize_field("type", &JsonSafeString("TSTypeAnnotation"));
        state.serialize_field("typeAnnotation", &annotation.type_annotation);
        state.serialize_span(Span::new(pattern.span().end, annotation.span.end));
        state.end();
    }
}
