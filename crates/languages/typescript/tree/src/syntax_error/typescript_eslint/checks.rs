//! The grammar errors that typescript-eslint throws from its own check of the tree, which tsc
//! reports from its checker and a host may let pass.

use std::borrow::Cow;

use oxc_ast::ast::{
    AccessorProperty, Function, MethodDefinition, MethodDefinitionKind, PropertyDefinition,
    VariableDeclaration, VariableDeclarationKind, VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;

use crate::{ProgramIdentifier, SyntaxError, Tree};

/// The codes of these checks, with typescript-eslint's words.
pub(crate) const CHECKS: [(u32, &str); 7] = [
    (1039, "Initializers are not permitted in ambient contexts."),
    (1221, "Generators are not allowed in an ambient context."),
    (
        1222,
        "A function signature cannot be declared as a generator.",
    ),
    (
        1263,
        "Declarations with initializers cannot also have definite assignment assertions.",
    ),
    (
        1264,
        "Declarations with definite assignment assertions must also have type annotations.",
    ),
    (
        1249,
        "A decorator can only decorate a method implementation, not an overload.",
    ),
    (1267, "Abstract property cannot have an initializer."),
];

/// The modifier errors typescript-eslint throws as it converts the tree, in tsc's words and where
/// oxc labels the modifier: 1024 and 1031.
const MODIFIER_CHECKS: [u32; 2] = [1024, 1031];

/// What typescript-eslint throws instead of 1249 for a decorator on an accessor without a body.
const DECORATOR_NOT_VALID: &str = "Decorators are not valid here.";

/// Whether typescript-eslint checks the errors of `code` itself.
pub(crate) fn checks(code: u32) -> bool {
    CHECKS.iter().any(|(number, _)| *number == code)
}

/// What typescript-eslint throws for the first such error of `errors` in `programs` of `tree`, and
/// where: at the node it checks, where oxc points at the `!`, the `*` or the name, or at a
/// modifier.
///
/// An error outside `programs`, such as a template expression's, is not one it checks there.
pub fn typescript_eslint_check<'e>(
    tree: &Tree,
    errors: impl IntoIterator<Item = &'e SyntaxError>,
    programs: impl IntoIterator<Item = ProgramIdentifier, IntoIter: Clone>,
) -> Option<(Cow<'static, str>, u32)> {
    let programs = programs.into_iter();
    let (error, message, program) = (errors.into_iter())
        .filter_map(|error| {
            let code = error.typescript_code?;
            let at = error.diagnostic.span.start_offset;
            let program = (programs.clone())
                .map(|program| tree.get_program(program))
                .find(|program| program.span.start <= at && at < program.span.end)?;
            if MODIFIER_CHECKS.contains(&code) {
                return Some((error, error.typescript_eslint_message()?, program));
            }
            let (_, message) = CHECKS.iter().find(|(number, _)| *number == code)?;
            Some((error, Cow::Borrowed(*message), program))
        })
        .min_by_key(|(error, ..)| error.diagnostic.span.start_offset)?;
    let at = error.diagnostic.span.start_offset;
    if error
        .typescript_code
        .is_some_and(|code| MODIFIER_CHECKS.contains(&code))
    {
        return Some((message, at));
    }
    let mut node = Node {
        at,
        kind: match error.typescript_code {
            Some(1221 | 1222) => Kind::Function,
            Some(1267) => Kind::Initializer,
            Some(1039) => Kind::AmbientVariable,
            Some(1249) => Kind::Decorator,
            _ => Kind::Declarator,
        },
        start: None,
        accessor: false,
    };
    node.visit_program(program);
    let message = if node.accessor {
        Cow::Borrowed(DECORATOR_NOT_VALID)
    } else {
        message
    };
    Some((message, node.start?))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A variable declarator or a class property.
    Declarator,
    Function,
    /// A class property's or accessor's initializer.
    Initializer,
    /// A `declare let` or `var`, or one with a type, that has an initializer; not a property's.
    AmbientVariable,
    /// A decorator on a method without a body, where oxc labels it.
    Decorator,
}

/// The start of the innermost node of the kind an error is about that holds `at`.
struct Node {
    at: u32,
    kind: Kind,
    start: Option<u32>,
    /// Whether the method a [`Kind::Decorator`] decorates is a getter or a setter.
    accessor: bool,
}

impl Node {
    const fn enter(&mut self, kind: Kind, holder: Span, start: u32) {
        if self.kind as u8 == kind as u8 && holder.start <= self.at && self.at < holder.end {
            self.start = Some(start);
        }
    }
}

impl<'a> Visit<'a> for Node {
    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        let kind = it.kind;
        for declarator in &it.declarations {
            let thrown = matches!(
                kind,
                VariableDeclarationKind::Let | VariableDeclarationKind::Var
            ) || declarator.type_annotation.is_some();
            if it.declare && thrown {
                self.enter(
                    Kind::AmbientVariable,
                    declarator.span,
                    declarator.span.start,
                );
            }
        }
        walk::walk_variable_declaration(self, it);
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        self.enter(Kind::Declarator, it.span, it.span.start);
        walk::walk_variable_declarator(self, it);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        self.enter(Kind::Declarator, it.span, it.span.start);
        if let Some(value) = &it.value {
            self.enter(Kind::Initializer, it.span, value.span().start);
        }
        walk::walk_property_definition(self, it);
    }

    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        if let Some(value) = &it.value {
            self.enter(Kind::Initializer, it.span, value.span().start);
        }
        walk::walk_accessor_property(self, it);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if self.kind == Kind::Decorator
            && let Some(decorator) = it.decorators.iter().find(|d| d.span.start == self.at)
        {
            self.start = Some(decorator.span.start);
            self.accessor = matches!(
                it.kind,
                MethodDefinitionKind::Get | MethodDefinitionKind::Set
            );
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        self.enter(Kind::Function, it.span, it.span.start);
        walk::walk_function(self, it, flags);
    }
}
