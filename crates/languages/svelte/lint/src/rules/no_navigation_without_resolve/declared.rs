//! The type a value is declared with, read from the annotations the file writes. Upstream asks
//! typescript-eslint whether a value's type is `ResolvedPathname` of `$app/types`; without a type
//! checker, this follows the annotations that state it: of a variable, a parameter, a property of
//! an interface or a type literal, a function's return, an `as` assertion and a type alias, and
//! the variables and functions another module exports with those annotations.

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, Expression, IdentifierReference, ImportDeclarationSpecifier, PropertyKey,
    TSPropertySignature, TSSignature, TSType, TSTypeName,
};
use oxc_semantic::SymbolId;
use rsvelte_typescript_semantic::semantic::Semantic;

/// How deep a type is followed, so aliases and initializers that refer to each other end.
const DEPTH: u8 = 16;

/// What a declared type is a union of, when each member is one this rule compares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Members {
    resolved: bool,
    null: bool,
    undefined: bool,
}

impl Members {
    const NULL: Self = Self {
        resolved: false,
        null: true,
        undefined: false,
    };
    const RESOLVED: Self = Self {
        resolved: true,
        null: false,
        undefined: false,
    };
    const UNDEFINED: Self = Self {
        resolved: false,
        null: false,
        undefined: true,
    };

    const fn union(self, other: Self) -> Self {
        Self {
            resolved: self.resolved || other.resolved,
            null: self.null || other.null,
            undefined: self.undefined || other.undefined,
        }
    }
}

/// What another module exports under a name: the type of its value, and what calling it returns.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Exported {
    pub(super) value: Option<Members>,
    pub(super) returns: Option<Members>,
}

/// The modules a document imports, when the host resolves them.
pub(super) trait Imports {
    fn export(&self, specifier: &str, name: &str) -> Option<Exported>;
}

pub(super) struct Declared<'s, 'a> {
    semantic: &'a Semantic,
    imports: Option<&'s dyn Imports>,
}

impl<'s, 'a> Declared<'s, 'a> {
    pub(super) const fn new(semantic: &'a Semantic, imports: Option<&'s dyn Imports>) -> Self {
        Self { semantic, imports }
    }

    /// The types a module's own `symbol` has, for a module that imports it.
    pub(super) fn exported(&self, symbol: SymbolId) -> Exported {
        Exported {
            value: self.symbol_type(symbol, DEPTH),
            returns: self.return_type(symbol, DEPTH),
        }
    }

    /// Whether `node` is declared `ResolvedPathname`; with `nullish`, also `null` or `undefined`
    /// alone, or `ResolvedPathname` with either, as upstream drops them before it compares.
    pub(super) fn allowed(&self, node: &'a Expression<'a>, nullish: bool) -> bool {
        let Some(members) = self.expression(node, DEPTH) else {
            return false;
        };
        if nullish && (members == Members::UNDEFINED || members == Members::NULL) {
            return true;
        }
        members.resolved && (nullish || !(members.null || members.undefined))
    }

    fn expression(&self, node: &'a Expression<'a>, depth: u8) -> Option<Members> {
        let depth = depth.checked_sub(1)?;
        match node {
            Expression::ParenthesizedExpression(inner) => self.expression(&inner.expression, depth),
            Expression::TSAsExpression(assertion) => {
                self.annotation(&assertion.type_annotation, depth)
            }
            Expression::TSTypeAssertion(assertion) => {
                self.annotation(&assertion.type_annotation, depth)
            }
            Expression::TSSatisfiesExpression(satisfies) => {
                self.expression(&satisfies.expression, depth)
            }
            Expression::TSNonNullExpression(non_null) => {
                let members = self.expression(&non_null.expression, depth)?;
                Some(Members {
                    resolved: members.resolved,
                    ..Members::default()
                })
                .filter(|members| members.resolved)
            }
            Expression::Identifier(identifier) => {
                self.symbol_type(self.reference(identifier)?, depth)
            }
            Expression::StaticMemberExpression(member) if !member.optional => {
                let object = self.object_type(&member.object, depth)?;
                self.property(object, member.property.name.as_str(), depth)
            }
            Expression::CallExpression(call) if !call.optional => {
                let Expression::Identifier(callee) = &call.callee else {
                    return None;
                };
                self.return_type(self.reference(callee)?, depth)
            }
            _ => None,
        }
    }

    fn reference(&self, identifier: &IdentifierReference<'_>) -> Option<SymbolId> {
        let reference = identifier.reference_id.get()?;
        self.semantic.scoping().get_reference(reference).symbol_id()
    }

    /// The type a symbol's declaration gives it: its annotation, a destructured property of it,
    /// or, without one, its initializer's.
    fn symbol_type(&self, symbol: SymbolId, depth: u8) -> Option<Members> {
        let declaration = self.semantic.scoping().symbol_declaration(symbol);
        match self.semantic.nodes().kind(declaration) {
            AstKind::VariableDeclarator(declarator) => {
                let path = path_to(&declarator.id, symbol)?;
                match (&declarator.type_annotation, &declarator.init) {
                    (Some(annotation), _) => {
                        self.along(Base::Type(&annotation.type_annotation), &path, depth)
                    }
                    (None, Some(init)) => self.along(Base::Value(init), &path, depth),
                    (None, None) => None,
                }
            }
            AstKind::ImportSpecifier(_) => self.imported(symbol)?.value,
            AstKind::FormalParameter(parameter) => {
                let path = path_to(&parameter.pattern, symbol)?;
                let annotation = parameter.type_annotation.as_ref()?;
                let members = self.along(Base::Type(&annotation.type_annotation), &path, depth)?;
                Some(if parameter.optional && path.is_empty() {
                    members.union(Members::UNDEFINED)
                } else {
                    members
                })
            }
            _ => None,
        }
    }

    /// The type at `path` (property names) from `base`.
    fn along(&self, base: Base<'a>, path: &[&str], depth: u8) -> Option<Members> {
        let Some((last, rest)) = path.split_last() else {
            return match base {
                Base::Type(annotation) => self.annotation(annotation, depth),
                Base::Value(value) => self.expression(value, depth),
            };
        };
        let mut object = match base {
            Base::Type(annotation) => annotation,
            Base::Value(value) => self.object_type(value, depth)?,
        };
        for key in rest {
            object = self.object_property(object, key, depth)?;
        }
        self.property(object, last, depth)
    }

    fn object_type(&self, node: &'a Expression<'a>, depth: u8) -> Option<&'a TSType<'a>> {
        let depth = depth.checked_sub(1)?;
        match node {
            Expression::ParenthesizedExpression(inner) => {
                self.object_type(&inner.expression, depth)
            }
            Expression::TSAsExpression(assertion) => Some(&assertion.type_annotation),
            Expression::TSSatisfiesExpression(satisfies) => {
                self.object_type(&satisfies.expression, depth)
            }
            Expression::Identifier(identifier) => {
                let symbol = self.reference(identifier)?;
                let declaration = self.semantic.scoping().symbol_declaration(symbol);
                match self.semantic.nodes().kind(declaration) {
                    AstKind::VariableDeclarator(declarator) => {
                        let path = path_to(&declarator.id, symbol)?;
                        let mut object = match (&declarator.type_annotation, &declarator.init) {
                            (Some(annotation), _) => &annotation.type_annotation,
                            (None, Some(init)) => self.object_type(init, depth)?,
                            (None, None) => return None,
                        };
                        for key in &path {
                            object = self.object_property(object, key, depth)?;
                        }
                        Some(object)
                    }
                    AstKind::FormalParameter(parameter) if !parameter.optional => {
                        let path = path_to(&parameter.pattern, symbol)?;
                        let mut object = &parameter.type_annotation.as_ref()?.type_annotation;
                        for key in &path {
                            object = self.object_property(object, key, depth)?;
                        }
                        Some(object)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The object type of a property, for a path through it.
    fn object_property(
        &self,
        annotation: &'a TSType<'a>,
        key: &str,
        depth: u8,
    ) -> Option<&'a TSType<'a>> {
        let property = self.property_signature(annotation, key, depth)?;
        if property.optional {
            return None;
        }
        Some(&property.type_annotation.as_ref()?.type_annotation)
    }

    fn property(&self, annotation: &'a TSType<'a>, key: &str, depth: u8) -> Option<Members> {
        let property = self.property_signature(annotation, key, depth)?;
        let members =
            self.annotation(&property.type_annotation.as_ref()?.type_annotation, depth)?;
        Some(if property.optional {
            members.union(Members::UNDEFINED)
        } else {
            members
        })
    }

    /// The property named `key` of an interface, with those it extends, or of a type literal.
    fn property_signature(
        &self,
        annotation: &'a TSType<'a>,
        key: &str,
        depth: u8,
    ) -> Option<&'a TSPropertySignature<'a>> {
        let depth = depth.checked_sub(1)?;
        match annotation {
            TSType::TSTypeLiteral(literal) => match own_property(&literal.members, key) {
                Own::Property(property) => Some(property),
                Own::Absent | Own::Unread => None,
            },
            TSType::TSParenthesizedType(inner) => {
                self.property_signature(&inner.type_annotation, key, depth)
            }
            TSType::TSTypeReference(reference) if reference.type_arguments.is_none() => {
                let TSTypeName::IdentifierReference(name) = &reference.type_name else {
                    return None;
                };
                self.named_property(self.reference(name)?, key, depth)
            }
            _ => None,
        }
    }

    /// The property named `key` of the interface or type alias `symbol` names; a generic one is
    /// not followed.
    fn named_property(
        &self,
        symbol: SymbolId,
        key: &str,
        depth: u8,
    ) -> Option<&'a TSPropertySignature<'a>> {
        let depth = depth.checked_sub(1)?;
        let declaration = self.semantic.scoping().symbol_declaration(symbol);
        match self.semantic.nodes().kind(declaration) {
            AstKind::TSInterfaceDeclaration(interface) if interface.type_parameters.is_none() => {
                match own_property(&interface.body.body, key) {
                    Own::Property(property) => return Some(property),
                    Own::Unread => return None,
                    Own::Absent => {}
                }
                interface.extends.iter().find_map(|heritage| {
                    let TSTypeName::IdentifierReference(name) = &heritage.type_name else {
                        return None;
                    };
                    if heritage.type_arguments.is_some() {
                        return None;
                    }
                    self.named_property(self.reference(name)?, key, depth)
                })
            }
            AstKind::TSTypeAliasDeclaration(alias) if alias.type_parameters.is_none() => {
                self.property_signature(&alias.type_annotation, key, depth)
            }
            _ => None,
        }
    }

    /// The return type a function declares, for a call of it.
    fn return_type(&self, symbol: SymbolId, depth: u8) -> Option<Members> {
        let declaration = self.semantic.scoping().symbol_declaration(symbol);
        let annotation = match self.semantic.nodes().kind(declaration) {
            AstKind::ImportSpecifier(_) => return self.imported(symbol)?.returns,
            AstKind::Function(function) if function.type_parameters.is_none() => {
                function.return_type.as_ref()?
            }
            AstKind::VariableDeclarator(declarator) => {
                let BindingPattern::BindingIdentifier(_) = &declarator.id else {
                    return None;
                };
                match declarator.init.as_ref()? {
                    Expression::ArrowFunctionExpression(arrow)
                        if arrow.type_parameters.is_none() =>
                    {
                        arrow.return_type.as_ref()?
                    }
                    Expression::FunctionExpression(function)
                        if function.type_parameters.is_none() =>
                    {
                        function.return_type.as_ref()?
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        self.annotation(&annotation.type_annotation, depth)
    }

    fn annotation(&self, annotation: &'a TSType<'a>, depth: u8) -> Option<Members> {
        let depth = depth.checked_sub(1)?;
        match annotation {
            TSType::TSNullKeyword(_) => Some(Members::NULL),
            TSType::TSUndefinedKeyword(_) => Some(Members::UNDEFINED),
            TSType::TSParenthesizedType(inner) => self.annotation(&inner.type_annotation, depth),
            TSType::TSUnionType(union) => union
                .types
                .iter()
                .try_fold(Members::default(), |members, member| {
                    Some(members.union(self.annotation(member, depth)?))
                }),
            TSType::TSTypeReference(reference) if reference.type_arguments.is_none() => {
                let TSTypeName::IdentifierReference(name) = &reference.type_name else {
                    return None;
                };
                let symbol = self.reference(name)?;
                let declaration = self.semantic.scoping().symbol_declaration(symbol);
                match self.semantic.nodes().kind(declaration) {
                    AstKind::ImportSpecifier(_) => {
                        let (source, name) = self.import_of(symbol)?;
                        (source == "$app/types" && name == "ResolvedPathname")
                            .then_some(Members::RESOLVED)
                    }
                    AstKind::TSTypeAliasDeclaration(alias) if alias.type_parameters.is_none() => {
                        self.annotation(&alias.type_annotation, depth)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// What the import that declares `symbol` names: the module and the export.
    fn import_of(&self, symbol: SymbolId) -> Option<(&'a str, &'a str)> {
        let nodes = self.semantic.nodes();
        let declaration = self.semantic.scoping().symbol_declaration(symbol);
        nodes.ancestor_ids(declaration).find_map(|id| {
            let AstKind::ImportDeclaration(import) = nodes.kind(id) else {
                return None;
            };
            import
                .specifiers
                .iter()
                .flatten()
                .find_map(|specifier| match specifier {
                    ImportDeclarationSpecifier::ImportSpecifier(specifier)
                        if specifier.local.symbol_id.get() == Some(symbol) =>
                    {
                        Some((
                            import.source.value.as_str()?,
                            specifier.imported.name().as_str(),
                        ))
                    }
                    _ => None,
                })
        })
    }

    /// What the module an import names exports under its name.
    fn imported(&self, symbol: SymbolId) -> Option<Exported> {
        let (specifier, name) = self.import_of(symbol)?;
        self.imports?.export(specifier, name)
    }
}

/// Where a path of properties starts: a declared type, or a value whose type is followed.
#[derive(Clone, Copy)]
enum Base<'a> {
    Type(&'a TSType<'a>),
    Value(&'a Expression<'a>),
}

/// The property names from a pattern to the binding of `symbol`; `None` through a default, a
/// rest, an array or a computed key, whose types this does not follow.
fn path_to<'p>(pattern: &'p BindingPattern<'_>, symbol: SymbolId) -> Option<Vec<&'p str>> {
    match pattern {
        BindingPattern::BindingIdentifier(identifier) => {
            (identifier.symbol_id.get() == Some(symbol)).then(Vec::new)
        }
        BindingPattern::ObjectPattern(object) => object.properties.iter().find_map(|property| {
            let mut path = path_to(&property.value, symbol)?;
            path.insert(0, static_key(&property.key)?);
            Some(path)
        }),
        BindingPattern::ArrayPattern(_) | BindingPattern::AssignmentPattern(_) => None,
    }
}

fn static_key<'k>(key: &'k PropertyKey<'_>) -> Option<&'k str> {
    match key {
        PropertyKey::StaticIdentifier(identifier) => Some(identifier.name.as_str()),
        PropertyKey::StringLiteral(literal) => literal.value.as_str(),
        _ => None,
    }
}

/// What a list of members says of the property named `key`.
enum Own<'m, 'a> {
    /// The last property of that name.
    Property(&'m TSPropertySignature<'a>),
    /// No member has that name.
    Absent,
    /// A method has that name, or a key is computed: its type is not read.
    Unread,
}

fn own_property<'m, 'a>(members: &'m [TSSignature<'a>], key: &str) -> Own<'m, 'a> {
    let mut found = Own::Absent;
    for member in members {
        let (member_key, property) = match member {
            TSSignature::TSPropertySignature(property) => (&property.key, Some(&**property)),
            TSSignature::TSMethodSignature(method) => (&method.key, None),
            TSSignature::TSIndexSignature(_)
            | TSSignature::TSCallSignatureDeclaration(_)
            | TSSignature::TSConstructSignatureDeclaration(_) => continue,
        };
        match (static_key(member_key), property) {
            (Some(name), _) if name != key => {}
            (Some(_), Some(property)) => found = Own::Property(property),
            (None, _) | (Some(_), None) => return Own::Unread,
        }
    }
    found
}
