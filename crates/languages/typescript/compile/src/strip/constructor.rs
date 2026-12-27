//! A method named `constructor` that TypeScript's parser reads as the class's constructor.

use oxc_allocator::Allocator;
use oxc_ast::ast::{Class, ClassElement, MethodDefinition, MethodDefinitionKind, PropertyKey};
use oxc_ast::builder::DummyAstBuilder;
use oxc_ast::{AstKind, AstType};
use oxc_ast_visit::{Visit, VisitMut, walk_mut};
use oxc_span::{GetSpan, Span};

/// Retypes the `static` constructors of every class it visits, before a lowering turns the
/// TypeScript in them into JavaScript.
pub(crate) struct StaticConstructors<'a> {
    allocator: &'a Allocator,
}

impl<'a> StaticConstructors<'a> {
    pub(crate) const fn new(allocator: &'a Allocator) -> Self {
        Self { allocator }
    }
}

impl<'a> VisitMut<'a> for StaticConstructors<'a> {
    fn visit_class(&mut self, it: &mut Class<'a>) {
        retype_static_constructors(it, self.allocator, drop);
        walk_mut::walk_class(self, it);
    }
}

/// Makes a constructor of each `static` or `async` method named `constructor` in `class`, when
/// the class holds TypeScript: tsc's parser reads such a method as the constructor, with its
/// modifiers, and its emit rewrites the constructor of a class it transforms without them.
/// `dropped` takes the span of each decorator it drops.
pub(super) fn retype_static_constructors<'a>(
    class: &mut Class<'a>,
    allocator: &'a Allocator,
    mut dropped: impl FnMut(Span),
) {
    let retyped = (class.body.body.iter()).any(|element| match element {
        ClassElement::MethodDefinition(method) => read_as_constructor(method),
        _ => false,
    });
    if !retyped || !holds_typescript(class) {
        return;
    }
    let b = DummyAstBuilder::new(allocator);
    for element in &mut class.body.body {
        if let ClassElement::MethodDefinition(method) = element
            && read_as_constructor(method)
        {
            method.kind = MethodDefinitionKind::Constructor;
            method.r#static = false;
            method.value.r#async = false;
            method
                .decorators
                .drain(..)
                .for_each(|decorator| dropped(decorator.span));
            method.key = PropertyKey::new_static_identifier(method.key.span(), "constructor", &b);
        }
    }
}

/// Whether tsc's parser reads `method` as a constructor that oxc's reads as a method: one named
/// `constructor` that is `static` or `async`, and not a generator or an accessor.
pub(crate) fn read_as_constructor(method: &MethodDefinition<'_>) -> bool {
    method.kind == MethodDefinitionKind::Method
        && (method.r#static || method.value.r#async)
        && !method.value.generator
        && match &method.key {
            PropertyKey::StaticIdentifier(name) => name.name == "constructor",
            PropertyKey::StaticStringLiteral(string) => string.value == "constructor",
            _ => false,
        }
}

/// Whether `class` holds syntax TypeScript's emit transforms: a node of TypeScript's own, or a
/// field of TypeScript's own set on a JavaScript node.
fn holds_typescript(class: &Class<'_>) -> bool {
    let mut find = FindTypeScript(false);
    find.visit_class(class);
    find.0
}

/// oxc generates its node kinds in the order of its source files, and TypeScript's file comes
/// last, so every kind from here on is TypeScript's: types, declarations and decorators.
const FIRST_TYPESCRIPT_KIND: u8 = AstType::TSThisParameter as u8;

struct FindTypeScript(bool);

impl<'a> Visit<'a> for FindTypeScript {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let own_kind = kind.ty() as u8 >= FIRST_TYPESCRIPT_KIND;
        // Each JavaScript node that carries a field only TypeScript sets.
        let own_field = match kind {
            AstKind::Class(it) => it.r#abstract || it.declare,
            AstKind::Function(it) => it.declare || it.r#type.is_typescript_syntax(),
            AstKind::FormalParameter(it) => it.optional || it.has_modifier(),
            AstKind::VariableDeclaration(it) => it.declare,
            AstKind::VariableDeclarator(it) => it.definite,
            AstKind::MethodDefinition(it) => {
                it.accessibility.is_some()
                    || it.r#override
                    || it.optional
                    || it.r#type.is_abstract()
            }
            AstKind::PropertyDefinition(it) => {
                it.accessibility.is_some()
                    || it.declare
                    || it.r#override
                    || it.readonly
                    || it.definite
                    || it.optional
                    || it.r#type.is_abstract()
            }
            AstKind::AccessorProperty(it) => {
                it.accessibility.is_some()
                    || it.declare
                    || it.r#override
                    || it.definite
                    || it.r#type.is_abstract()
            }
            _ => false,
        };
        self.0 |= own_kind || own_field;
    }
}
