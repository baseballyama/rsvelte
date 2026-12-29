//! The node around oxc's label that decides what acorn reports, found as the tree is walked.

use oxc_ast::ast::{Declaration, Expression, Function, MethodDefinitionKind, TSModuleReference};
use oxc_ast::{AstKind, AstType};
use oxc_ast_visit::Visit;
use oxc_span::GetSpan;

use super::word::Home;
use crate::namespace_redeclarations::rewritten;

mod members;
use members::{field, generic_head, head, public_value};

/// What acorn reports about a node around oxc's label, found as the tree is walked.
#[derive(Debug)]
pub struct Locator {
    label: oxc_span::Span,
    find: Find,
    pub(super) found: Option<(u32, AstType)>,
    pub(super) rest: AroundRest,
    /// For [`Find::Redeclared`], whether the first declaration is a type alias or an interface.
    pub(super) first_is_type: bool,
    /// For [`Find::Redeclared`], whether a declaration is one TypeScript's emit rewrites: either
    /// one an enum or a namespace, or the first a value a namespace exports, whose name it reads
    /// from the namespace. The outermost node that decides wins.
    pub(super) rewritten: Option<bool>,
    /// For [`Find::Redeclared`], whether a declaration is a function without a body, whose name
    /// acorn does not declare.
    pub(super) bodiless: bool,
    /// For [`Find::Home`], where acorn reads the name the label is.
    pub(super) home: Option<Home>,
    /// For [`Find::UncheckedName`], whether acorn checks the names of the innermost parameter
    /// list that holds the label.
    parameters_checked: Option<bool>,
    /// Whether the walk took in any node: a part oxc could not read has no tree.
    pub(super) walked: bool,
    /// For [`Find::Heads`], every head of the tree.
    pub(super) heads: Vec<Head>,
    /// For [`Find::Heads`], the parameter list of the method the walk last entered, and whether
    /// the method is a constructor.
    method_parameters: (oxc_span::Span, bool),
    /// For [`Find::Heads`], the parameter lists around the node the walk entered last, innermost
    /// last, with what a parameter of each is.
    parameter_lists: Vec<(oxc_span::Span, Of)>,
    /// For [`Find::ArrowStop`], the arrow, if acorn reads its typed head as an expression, which
    /// oxc does not.
    pub(super) typed_arrow: Option<oxc_span::Span>,
}

/// What comes before a class member's name or a parameter's pattern, after its decorators.
#[derive(Clone, Copy, Debug)]
pub(super) struct Head {
    pub(super) span: oxc_span::Span,
    pub(super) of: Of,
    /// Whether the field it is before has an initializer and a public name.
    pub(super) initialized: bool,
    /// Whether the field it is before has a type annotation.
    pub(super) typed: bool,
}

/// What a head is before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Method,
    Field,
    Parameter,
    /// A parameter of a class or object method, whose modifiers acorn-typescript reads.
    MethodParameter,
    /// A parameter of a constructor, which TypeScript's emit makes a property with a modifier.
    ConstructorParameter,
    /// An object literal's property with a value, or a shorthand one.
    ObjectProperty,
    /// An object literal's method, getter or setter.
    ObjectMethod,
}

/// The span of a class member's key, where it is a public name.
fn public_key(key: &oxc_ast::ast::PropertyKey<'_>) -> Option<oxc_span::Span> {
    (!key.is_private_identifier()).then(|| key.span())
}

/// What decides how acorn reads an optional rest element, from the nodes around it.
#[derive(Clone, Copy, Debug)]
pub(super) struct AroundRest {
    /// Under a `declare`, where acorn checks no pattern.
    pub(super) ambient: bool,
    /// How acorn reads the innermost parameter list.
    pub(super) reading: Reading,
    /// What holds the patterns entered last.
    pub(super) holder: Holder,
    /// The innermost rest element, and what holds it.
    pub(super) rest: Option<(oxc_span::Span, Holder)>,
}

/// How acorn reads a parameter list.
#[derive(Clone, Copy, Debug)]
pub(super) enum Reading {
    /// As bindings, which may not be optional patterns.
    Binding,
    /// As a parenthesized expression, or an async function's arguments, turned into parameters.
    Arrow { is_async: bool },
    /// As a type, which checks no pattern.
    Type,
}

/// What holds a rest element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Holder {
    Parameters,
    Array,
    Object,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Find {
    /// What decides how acorn reads the rest element whose `?` is the label.
    OptionalRest,
    /// The class accessor without a body whose key is the label.
    BodilessAccessor,
    /// The head, after its decorators, of the class method with type parameters whose modifier
    /// is the label, an accessor too where `accessor`: acorn-typescript rejects a method's
    /// `declare` or `readonly` only where a `(` follows its name.
    GenericMethodModifier { accessor: bool },
    /// The node that declares the label as a name acorn reads without checking it: a type
    /// parameter's, a mapped type's key, or a parameter of a signature or of a function without
    /// a body.
    UncheckedName,
    /// The function declaration whose body is the label, which acorn-typescript reports an
    /// implementation in an ambient context at; it reads a method's body without a check.
    Implementation,
    /// The initializer of the class field or accessor whose key is the label.
    Initializer,
    /// The tagged template whose template is the label, when its tag is an optional chain.
    OptionalTag,
    /// The function without a body whose parameter is the label, innermost, where acorn reads
    /// an initializer without a check; a signature's parameter it rejects.
    BodilessParameter,
    /// The class field or accessor with a public name whose initializer is the label.
    PublicFieldValue,
    /// The type alias, interface, class member with a public name or enum member whose name is
    /// the label, or the parameter list around it or the signature or function without a body
    /// that holds it, where the label redeclares the name the span is.
    Redeclared(oxc_span::Span),
    /// The binding pattern of a template's block that holds the label, outside any function's
    /// parameters.
    BlockPattern,
    /// Where acorn reads the name the label is: the innermost function, class static block or
    /// class field initializer around it.
    Home,
    /// The class declaration the label is, which TypeScript's emit keeps as JavaScript.
    KeptClass,
    /// The import alias of a name whose `import` is the label, which TypeScript's emit keeps as
    /// a `var` wherever it stands.
    NameAlias,
    /// The heads of every class member with a name and every parameter; it needs no label.
    Heads,
    /// The type around the label that acorn-typescript reads without checking its names: an
    /// annotation, type arguments, an assertion's type or an `implements` clause, and with
    /// `parameters`, type parameters.
    InType { parameters: bool },
    /// Where acorn ends the expression before the arrow that is the label, which a line break
    /// keeps it from taking: before the arrow's type parameters or its return type, or at the
    /// arrow.
    ArrowStop,
}

impl Locator {
    pub(super) const fn new(start: u32, end: u32, find: Find) -> Self {
        Self {
            label: oxc_span::Span::new(start, end),
            find,
            found: None,
            first_is_type: false,
            rewritten: None,
            bodiless: false,
            home: None,
            parameters_checked: None,
            walked: false,
            heads: Vec::new(),
            method_parameters: (oxc_span::Span::new(0, 0), false),
            parameter_lists: Vec::new(),
            typed_arrow: None,
            rest: AroundRest {
                ambient: false,
                reading: Reading::Binding,
                holder: Holder::Parameters,
                rest: None,
            },
        }
    }

    fn enter_around_rest(&mut self, kind: AstKind<'_>) {
        let around = &mut self.rest;
        let reading = match kind {
            AstKind::Function(it) => {
                around.ambient |= it.declare;
                Reading::Binding
            }
            AstKind::ArrowFunctionExpression(it) => Reading::Arrow {
                is_async: it.r#async,
            },
            AstKind::TSFunctionType(_)
            | AstKind::TSConstructorType(_)
            | AstKind::TSMethodSignature(_)
            | AstKind::TSCallSignatureDeclaration(_)
            | AstKind::TSConstructSignatureDeclaration(_) => Reading::Type,
            AstKind::Class(it) => return around.ambient |= it.declare,
            AstKind::VariableDeclaration(it) => return around.ambient |= it.declare,
            AstKind::TSNamespaceDeclaration(it) => return around.ambient |= it.declare,
            AstKind::TSExternalModuleDeclaration(it) => return around.ambient |= it.declare,
            AstKind::TSGlobalDeclaration(it) => return around.ambient |= it.declare,
            AstKind::ArrayPattern(_) => return around.holder = Holder::Array,
            AstKind::ObjectPattern(_) => return around.holder = Holder::Object,
            AstKind::FormalParameterRest(it) => {
                return around.rest = Some((it.rest.span, Holder::Parameters));
            }
            // A rest parameter's element is the rest parameter itself.
            AstKind::BindingRestElement(it) => {
                if around.rest != Some((it.span, Holder::Parameters)) {
                    around.rest = Some((it.span, around.holder));
                }
                return;
            }
            _ => return,
        };
        around.reading = reading;
        around.holder = Holder::Parameters;
    }

    fn enter_redeclared(&mut self, first: oxc_span::Span, kind: AstKind<'_>, around: bool) {
        // The innermost holder of parameters around the label decides: a signature or a function
        // without a body, whose parameter names acorn does not check, or the parameter list of
        // one that has a body.
        if let Some(checked) = parameters_checked(kind).filter(|_| around) {
            self.found = (!checked).then(|| (kind.span().start, kind.ty()));
        }
        if let AstKind::Function(it) = kind {
            self.bodiless |= it.is_declaration()
                && it.body.is_none()
                && (it.id.as_ref()).is_some_and(|id| id.span == self.label || id.span == first);
        }
        let rewritten = match kind {
            // TypeScript binds the name to its first declaration, so the emit reads the namespace's
            // property only where that one is exported and nothing after it binds the name anew.
            AstKind::TSModuleBlock(block) => rewritten(block, first),
            AstKind::TSEnumDeclaration(it) => {
                (it.id.span == self.label || it.id.span == first).then_some(true)
            }
            AstKind::TSNamespaceDeclaration(it) => {
                (it.id.span == self.label || it.id.span == first).then_some(true)
            }
            _ => None,
        };
        self.rewritten = self.rewritten.or(rewritten);
        if rewritten == Some(true) {
            return;
        }
        let name = match kind {
            AstKind::FormalParameters(it) if around && self.found.is_none() => {
                return self.found = Some((it.span.start, kind.ty()));
            }
            AstKind::TSTypeAliasDeclaration(it) => Some(it.id.span),
            AstKind::TSInterfaceDeclaration(it) => Some(it.id.span),
            AstKind::PropertyDefinition(it) => public_key(&it.key),
            AstKind::MethodDefinition(it) => public_key(&it.key),
            AstKind::AccessorProperty(it) => public_key(&it.key),
            AstKind::TSEnumMember(it) => Some(it.id.span()),
            _ => None,
        };
        let Some(name) = name else { return };
        self.first_is_type |= name == first;
        if name == self.label {
            self.found = Some((name.start, kind.ty()));
        }
    }

    fn enter_head(&mut self, kind: AstKind<'_>) {
        match kind {
            AstKind::MethodDefinition(it) => {
                let constructor = it.kind == MethodDefinitionKind::Constructor;
                self.method_parameters = (it.value.params.span, constructor);
            }
            AstKind::ObjectMethodProperty(it) => {
                self.method_parameters = (it.value.params.span, false);
            }
            AstKind::FormalParameters(it) => {
                let of = match self.method_parameters {
                    (method, true) if method == it.span => Of::ConstructorParameter,
                    (method, false) if method == it.span => Of::MethodParameter,
                    _ => Of::Parameter,
                };
                self.close_parameter_lists(it.span);
                self.parameter_lists.push((it.span, of));
            }
            _ => {}
        }
        let Some(mut head) = head(kind) else { return };
        // A parameter belongs to the innermost list around it, not to a method's around that.
        if head.of == Of::Parameter {
            self.close_parameter_lists(head.span);
            head.of = self
                .parameter_lists
                .last()
                .map_or(Of::Parameter, |list| list.1);
        }
        self.heads.push(head);
    }

    /// Forgets the parameter lists that end before `span`, which the walk, outer nodes first, has
    /// left.
    fn close_parameter_lists(&mut self, span: oxc_span::Span) {
        while self
            .parameter_lists
            .last()
            .is_some_and(|list| !list.0.contains_inclusive(span))
        {
            self.parameter_lists.pop();
        }
    }

    fn enter_home(&mut self, kind: AstKind<'_>) {
        if let Some((governs, home)) = governed(kind)
            && governs.contains_inclusive(self.label)
        {
            self.home = Some(home);
        }
    }

    /// The spans whose nodes decide what the locator finds: those around each, those in each,
    /// and no other node. The label, and for a second declaration the first one's name.
    pub fn regions(&self) -> impl Iterator<Item = oxc_span::Span> {
        let first = match self.find {
            Find::Redeclared(first) => Some(first),
            _ => None,
        };
        std::iter::once(self.label).chain(first)
    }

    fn enter_unchecked_name(&mut self, kind: AstKind<'_>, around: bool) {
        if around && let Some((parameters, checked)) = parameter_list(kind) {
            self.parameters_checked = parameters.contains_inclusive(self.label).then_some(checked);
        }
        let name = match kind {
            AstKind::TSTypeParameter(it) => Some(it.name.span),
            AstKind::TSMappedType(it) => Some(it.key.span),
            AstKind::BindingIdentifier(it) if self.parameters_checked == Some(false) => {
                Some(it.span)
            }
            _ => None,
        };
        if name == Some(self.label) {
            self.found = Some((kind.span().start, kind.ty()));
        }
    }

    fn enter_block_pattern(&mut self, kind: AstKind<'_>, around: bool) {
        let holds = match kind {
            AstKind::FormalParameters(_) => true,
            AstKind::FormalParameter(_) => self.found.is_none(),
            _ => false,
        };
        if around && holds {
            self.found = Some((kind.span().start, kind.ty()));
        }
    }

    fn enter_bodiless_parameter(&mut self, kind: AstKind<'_>) {
        if let Some((parameters, _)) = parameter_list(kind)
            && parameters.contains_inclusive(self.label)
        {
            let bodiless = matches!(kind, AstKind::Function(it) if it.body.is_none());
            self.found = bodiless.then(|| (kind.span().start, kind.ty()));
        }
    }

    fn enter_arrow(&mut self, kind: AstKind<'_>) {
        let AstKind::ArrowFunctionExpression(it) = kind else {
            return;
        };
        let head_end = it
            .return_type
            .as_ref()
            .map_or(it.params.span.end, |t| t.span.end);
        if !(head_end..it.body.span().start).contains(&self.label.start) {
            return;
        }
        let stop = match (&it.type_parameters, &it.return_type) {
            (Some(_), _) => it.params.span.start,
            (None, Some(returned)) => returned.span.start,
            (None, None) => self.label.start,
        };
        self.found = Some((stop, kind.ty()));
        // acorn reads no rest element in a parenthesized expression.
        let params = &it.params;
        let typed = (params.items.iter()).any(|parameter| parameter.type_annotation.is_some());
        let readable = it.type_parameters.is_some() || (typed && params.rest.is_none());
        self.typed_arrow = readable.then_some(it.span);
    }

    /// Takes in a node of the walk, outer nodes before inner ones.
    pub fn enter(&mut self, kind: AstKind<'_>) {
        self.walked = true;
        let around = kind.span().contains_inclusive(self.label);
        if matches!(self.find, Find::OptionalRest) {
            if around {
                self.enter_around_rest(kind);
            }
            return;
        }
        if matches!(self.find, Find::UncheckedName) {
            return self.enter_unchecked_name(kind, around);
        }
        if let Find::Redeclared(first) = self.find {
            return self.enter_redeclared(first, kind, around);
        }
        if matches!(self.find, Find::Home) {
            return self.enter_home(kind);
        }
        if matches!(self.find, Find::Heads) {
            return self.enter_head(kind);
        }
        if let Find::InType { parameters } = self.find {
            let held = match kind {
                AstKind::TSTypeParameterDeclaration(it) if parameters => Some(it.span),
                _ => unchecked_type(kind),
            };
            if self.found.is_none() && held.is_some_and(|t| t.contains_inclusive(self.label)) {
                self.found = Some((kind.span().start, kind.ty()));
            }
            return;
        }
        if matches!(self.find, Find::BlockPattern) {
            return self.enter_block_pattern(kind, around);
        }
        if matches!(self.find, Find::BodilessParameter) {
            return self.enter_bodiless_parameter(kind);
        }
        if matches!(self.find, Find::ArrowStop) {
            return self.enter_arrow(kind);
        }
        let found = match (self.find, kind) {
            (Find::BodilessAccessor, AstKind::MethodDefinition(it))
                if it.key.span() == self.label
                    && it.kind.is_accessor()
                    && it.value.body.is_none() =>
            {
                it.span.start
            }
            (Find::GenericMethodModifier { accessor }, AstKind::MethodDefinition(it))
                if let Some(head) = generic_head(it, self.label, accessor) =>
            {
                head
            }
            (Find::Implementation, AstKind::ExportDeclaration(it))
                if let Declaration::FunctionDeclaration(function) = &it.declaration
                    && function.declare
                    && implements(function, self.label) =>
            {
                function.span.start
            }
            (Find::Implementation, AstKind::Function(it))
                if self.found.is_none() && it.is_declaration() && implements(it, self.label) =>
            {
                it.span.start
            }
            (Find::PublicFieldValue, _)
                if public_value(kind).is_some_and(|value| value.span() == self.label) =>
            {
                kind.span().start
            }
            (Find::OptionalTag, AstKind::TaggedTemplateExpression(it))
                if it.quasi.span == self.label && optional_chain(&it.tag) =>
            {
                it.span.start
            }
            (Find::KeptClass, AstKind::Class(it)) if it.span == self.label && !it.declare => {
                it.span.start
            }
            (Find::NameAlias, AstKind::TSImportEqualsDeclaration(it))
                if it.span.start == self.label.start
                    && !matches!(
                        it.module_reference,
                        TSModuleReference::ExternalModuleReference(_)
                    ) =>
            {
                it.span.start
            }
            (Find::Initializer, _) => match field(kind) {
                Some((key, Some(value))) if key.span() == self.label => value.span().start,
                _ => return,
            },
            _ => return,
        };
        self.found = Some((found, kind.ty()));
    }
}

/// Whether `tag` is an optional chain: a member or a call with `?.` in it. A `!` that is the tag
/// itself ends the chain; a member or a call after a `!` goes on with it.
fn optional_chain(tag: &Expression<'_>) -> bool {
    if matches!(
        tag,
        Expression::TSNonNullExpression(_) | Expression::TSInstantiationExpression(_)
    ) {
        return false;
    }
    let mut link = tag;
    loop {
        link = match link {
            Expression::StaticMemberExpression(it) if !it.optional => &it.object,
            Expression::ComputedMemberExpression(it) if !it.optional => &it.object,
            Expression::PrivateFieldExpression(it) if !it.optional => &it.object,
            Expression::CallExpression(it) if !it.optional => &it.callee,
            Expression::TSNonNullExpression(it) => &it.expression,
            Expression::StaticMemberExpression(_)
            | Expression::ComputedMemberExpression(_)
            | Expression::PrivateFieldExpression(_)
            | Expression::CallExpression(_) => return true,
            _ => return false,
        };
    }
}

/// The type `kind` holds whose names acorn-typescript reads without a check, where it holds one.
fn unchecked_type(kind: AstKind<'_>) -> Option<oxc_span::Span> {
    Some(match kind {
        AstKind::TSTypeAnnotation(it) => it.span,
        AstKind::TSTypeParameterInstantiation(it) => it.span,
        AstKind::TSAsExpression(it) => it.type_annotation.span(),
        AstKind::TSSatisfiesExpression(it) => it.type_annotation.span(),
        AstKind::TSTypeAssertion(it) => it.type_annotation.span(),
        AstKind::TSClassImplements(it) => it.span,
        _ => return None,
    })
}

/// Whether acorn checks the names of the parameters `kind` holds, where it holds any.
fn parameters_checked(kind: AstKind<'_>) -> Option<bool> {
    parameter_list(kind).map(|(_, checked)| checked)
}

/// The parameter list `kind` holds, and whether acorn checks its names: those of a function with
/// a body.
fn parameter_list(kind: AstKind<'_>) -> Option<(oxc_span::Span, bool)> {
    Some(match kind {
        AstKind::Function(it) => (it.params.span, it.body.is_some()),
        AstKind::ArrowFunctionExpression(it) => (it.params.span, true),
        AstKind::TSFunctionType(it) => (it.params.span, false),
        AstKind::TSConstructorType(it) => (it.params.span, false),
        AstKind::TSMethodSignature(it) => (it.params.span, false),
        AstKind::TSCallSignatureDeclaration(it) => (it.params.span, false),
        AstKind::TSConstructSignatureDeclaration(it) => (it.params.span, false),
        _ => return None,
    })
}

/// The home `kind` is, and the source it governs, where acorn reads a name in that home.
pub(super) fn governed(kind: AstKind<'_>) -> Option<(oxc_span::Span, Home)> {
    let function = |span, is_async, is_generator| {
        Some((
            span,
            Home::Function {
                is_async,
                is_generator,
            },
        ))
    };
    match kind {
        // acorn reads a declaration's name before it enters the function, and an expression's in
        // it.
        AstKind::Function(it) => {
            let id = it.id.as_ref().filter(|_| it.is_declaration());
            let start = id.map_or(it.span.start, |id| id.span.end);
            function(
                oxc_span::Span::new(start, it.span.end),
                it.r#async,
                it.generator,
            )
        }
        // acorn reads an arrow's parameters before it knows they are an arrow's.
        AstKind::ArrowFunctionExpression(it) => function(it.body.span(), it.r#async, false),
        AstKind::StaticBlock(it) => Some((it.span, Home::StaticBlock)),
        AstKind::PropertyDefinition(it) => Some((it.value.as_ref()?.span(), Home::Initializer)),
        AstKind::AccessorProperty(it) => Some((it.value.as_ref()?.span(), Home::Initializer)),
        _ => None,
    }
}

impl<'a> Visit<'a> for Locator {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        self.enter(kind);
    }
}

/// What `find` finds around `start..end` in the tree `visit` walks.
pub(super) fn locate(
    start: u32,
    end: u32,
    find: Find,
    visit: impl FnOnce(&mut Locator),
) -> Option<(u32, AstType)> {
    let mut locator = Locator::new(start, end, find);
    visit(&mut locator);
    locator.found
}

/// Whether the body of `function` is `label`.
fn implements(function: &Function<'_>, label: oxc_span::Span) -> bool {
    (function.body.as_ref()).is_some_and(|body| body.span.start == label.start)
}
