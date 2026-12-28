//! A `static` that ends its line in a class body, as acorn-typescript reads it: a field named
//! `static`, with the modifiers before it, where oxc reads, as tsc does, the modifier of the
//! member on the next line.

use oxc_allocator::{Allocator, TakeIn, Vec as ArenaVec};
use oxc_ast::ast::{
    ClassBody, ClassElement, Decorator, IdentifierName, PropertyDefinitionType, PropertyKey,
    TSAccessibility,
};
use oxc_ast::builder::DummyAstBuilder;
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_parser::{Kind, Token};
use oxc_span::{GetSpan, Span};

/// Splits each member of `program` whose `static` ends its line into that field and the member.
pub(super) fn split<'a>(
    allocator: &'a Allocator,
    program: &mut oxc_ast::ast::Program<'a>,
    tokens: &[Token],
) {
    let ends_line = |pair: &[Token]| pair[0].kind() == Kind::Static && pair[1].is_on_new_line();
    if !tokens.windows(2).any(ends_line) {
        return;
    }
    let b = DummyAstBuilder::new(allocator);
    Split { b, tokens }.visit_program(program);
}

struct Split<'a, 't> {
    b: DummyAstBuilder<'a>,
    tokens: &'t [Token],
}

/// The modifiers of a member that move to the field when they come before its `static`.
struct Modifiers<'m, 'a> {
    span: &'m mut Span,
    decorators: &'m mut ArenaVec<'a, Decorator<'a>>,
    key: u32,
    accessibility: &'m mut Option<TSAccessibility>,
    r#static: &'m mut bool,
    r#override: &'m mut bool,
    declare: Option<&'m mut bool>,
    readonly: Option<&'m mut bool>,
}

impl<'a> VisitMut<'a> for Split<'a, '_> {
    fn visit_class_body(&mut self, it: &mut ClassBody<'a>) {
        walk_mut::walk_class_body(self, it);
        if !it
            .body
            .iter()
            .any(|element| self.static_token(element).is_some())
        {
            return;
        }
        let mut body = ArenaVec::with_capacity_in(it.body.len() + 1, &self.b);
        for mut element in it.body.take_in(&self.b) {
            let at = self.static_token(&element);
            if let Some(field) = at.and_then(|at| self.field(&mut element, at)) {
                body.push(field);
            }
            body.push(element);
        }
        it.body = body;
    }
}

impl<'a> Split<'a, '_> {
    /// The index of the `static` token of `element`, when a line break follows it.
    fn static_token(&self, element: &ClassElement<'_>) -> Option<usize> {
        let (span, decorators, key, r#static) = match element {
            ClassElement::MethodDefinition(it) => (it.span, &it.decorators, &it.key, it.r#static),
            ClassElement::PropertyDefinition(it) => (it.span, &it.decorators, &it.key, it.r#static),
            ClassElement::AccessorProperty(it) => (it.span, &it.decorators, &it.key, it.r#static),
            _ => return None,
        };
        if !r#static {
            return None;
        }
        let head = decorators.last().map_or(span.start, |last| last.span.end);
        let first = self.tokens.partition_point(|token| token.start() < head);
        let end = self
            .tokens
            .partition_point(|token| token.start() < key.span().start);
        let at = first
            + self.tokens[first..end]
                .iter()
                .position(|t| t.kind() == Kind::Static)?;
        self.tokens
            .get(at + 1)
            .filter(|next| next.is_on_new_line())
            .map(|_| at)
    }

    /// The field named `static` that the tokens before the one at `at` declare; `element` keeps
    /// what follows, without the modifiers before it.
    fn field(&self, element: &mut ClassElement<'a>, at: usize) -> Option<ClassElement<'a>> {
        let modifiers = modifiers(element)?;
        let start = modifiers.span.start;
        let first = self.tokens.partition_point(|token| token.start() < start);
        let before = &self.tokens[first..at];
        let after = &self.tokens[at + 1..];
        let after = &after[..after.partition_point(|token| token.start() < modifiers.key)];
        let has = |tokens: &[Token], kind: Kind| tokens.iter().any(|token| token.kind() == kind);
        let static_span = Span::new(self.tokens[at].start(), self.tokens[at].end());
        let field = ClassElement::new_property_definition(
            Span::new(start, static_span.end),
            PropertyDefinitionType::PropertyDefinition,
            modifiers.decorators.take_in(&self.b),
            PropertyKey::StaticIdentifier(IdentifierName::boxed(static_span, "static", &self.b)),
            None,
            None,
            false,
            has(before, Kind::Declare),
            has(before, Kind::Override),
            false,
            false,
            has(before, Kind::Readonly),
            accessibility(before),
            &self.b,
        );
        modifiers.span.start = self.tokens[at + 1].start();
        *modifiers.r#static = false;
        *modifiers.accessibility = modifiers.accessibility.and(accessibility(after));
        *modifiers.r#override &= has(after, Kind::Override);
        if let Some(declare) = modifiers.declare {
            *declare &= has(after, Kind::Declare);
        }
        if let Some(readonly) = modifiers.readonly {
            *readonly &= has(after, Kind::Readonly);
        }
        Some(field)
    }
}

/// The modifiers of `element`, a method, a field or an accessor.
fn modifiers<'m, 'a>(element: &'m mut ClassElement<'a>) -> Option<Modifiers<'m, 'a>> {
    Some(match element {
        ClassElement::MethodDefinition(it) => {
            let it = &mut **it;
            Modifiers {
                key: it.key.span().start,
                span: &mut it.span,
                decorators: &mut it.decorators,
                accessibility: &mut it.accessibility,
                r#static: &mut it.r#static,
                r#override: &mut it.r#override,
                declare: None,
                readonly: None,
            }
        }
        ClassElement::PropertyDefinition(it) => {
            let it = &mut **it;
            Modifiers {
                key: it.key.span().start,
                span: &mut it.span,
                decorators: &mut it.decorators,
                accessibility: &mut it.accessibility,
                r#static: &mut it.r#static,
                r#override: &mut it.r#override,
                declare: Some(&mut it.declare),
                readonly: Some(&mut it.readonly),
            }
        }
        ClassElement::AccessorProperty(it) => {
            let it = &mut **it;
            Modifiers {
                key: it.key.span().start,
                span: &mut it.span,
                decorators: &mut it.decorators,
                accessibility: &mut it.accessibility,
                r#static: &mut it.r#static,
                r#override: &mut it.r#override,
                declare: Some(&mut it.declare),
                readonly: None,
            }
        }
        _ => return None,
    })
}

/// The accessibility one of `tokens` declares.
fn accessibility(tokens: &[Token]) -> Option<TSAccessibility> {
    tokens.iter().find_map(|token| match token.kind() {
        Kind::Public => Some(TSAccessibility::Public),
        Kind::Private => Some(TSAccessibility::Private),
        Kind::Protected => Some(TSAccessibility::Protected),
        _ => None,
    })
}
