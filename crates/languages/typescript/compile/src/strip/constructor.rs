//! A method named `constructor` that TypeScript's parser reads as the class's constructor.

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{Class, ClassElement, MethodDefinition, MethodDefinitionKind, PropertyKey};
use oxc_ast::builder::DummyAstBuilder;
use oxc_ast_visit::Visit;
use oxc_span::GetSpan;

/// Makes a constructor of each `static` or `async` method named `constructor` in `class`, when
/// the class holds TypeScript: tsc's parser reads such a method as the constructor, with its
/// modifiers, and its emit rewrites the constructor of a class it transforms without them.
pub(super) fn retype_static_constructors<'a>(class: &mut Class<'a>, allocator: &'a Allocator) {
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
            method.decorators.clear();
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

/// Whether `class` holds syntax TypeScript's emit transforms: a type, a decorator or a modifier
/// of TypeScript's own.
fn holds_typescript(class: &Class<'_>) -> bool {
    let mut find = FindTypeScript(class.r#abstract || class.declare);
    find.visit_class(class);
    find.0
}

struct FindTypeScript(bool);

impl<'a> Visit<'a> for FindTypeScript {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        self.0 |= match kind {
            AstKind::Decorator(_)
            | AstKind::TSTypeAnnotation(_)
            | AstKind::TSTypeParameterDeclaration(_)
            | AstKind::TSTypeParameterInstantiation(_)
            | AstKind::TSClassImplements(_)
            | AstKind::TSIndexSignature(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSTypeAssertion(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::TSInstantiationExpression(_) => true,
            AstKind::MethodDefinition(it) => {
                it.accessibility.is_some()
                    || it.r#override
                    || it.optional
                    || it.r#type.is_abstract()
                    || it.value.body.is_none()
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
                    || it.r#override
                    || it.definite
                    || it.r#type.is_abstract()
            }
            AstKind::FormalParameter(it) => it.has_modifier(),
            _ => false,
        };
    }
}
