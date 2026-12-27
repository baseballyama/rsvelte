//! Upstream's `ClassBody` analysis: the state fields a class declares, by field or by a first
//! assignment in its constructor, and the private name each public one keeps its signal in.

use std::borrow::Cow;

use oxc_ast::ast::{
    AssignmentOperator, ClassBody, ClassElement, Expression, MemberExpression,
    MethodDefinitionKind, PrivateFieldExpression, PropertyKey, Statement,
};
use oxc_ast_visit::{Visit, walk};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::resolve::{Resolution, is_derived_rune, is_state_rune};
use rsvelte_typescript_tree::{document_span, node_span};
use rustc_hash::{FxHashMap, FxHashSet};

use super::validation::Unit;

/// A field a state or a derived rune declares.
#[derive(Clone)]
pub(super) struct StateField {
    /// The field's name, with its `#` when private.
    pub name: Box<str>,
    pub rune: &'static str,
    /// The private name, without `#`, that holds the signal.
    pub key: Box<str>,
    /// The field definition, or the constructor's assignment, that declares it.
    pub at: oxc_span::Span,
    pub constructor: bool,
    /// The private getter, without `#`, that an optional chain reads the field through, as a
    /// `$.get(…)` around the read would break the chain.
    pub getter: Option<Box<str>>,
}

impl StateField {
    pub(super) fn is_private(&self) -> bool {
        self.name.starts_with('#')
    }

    pub(super) fn is_state(&self) -> bool {
        is_state_rune(self.rune)
    }
}

/// The state fields of one class body, in the order upstream declares them.
#[derive(Default)]
pub(super) struct ClassFields {
    fields: Vec<StateField>,
    by_name: FxHashMap<Box<str>, usize>,
}

impl ClassFields {
    pub(super) fn get(&self, name: &str) -> Option<&StateField> {
        self.by_name.get(name).map(|&i| &self.fields[i])
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &StateField> {
        self.fields.iter()
    }

    pub(super) const fn len(&self) -> usize {
        self.fields.len()
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

/// What a name in the class body already is, as upstream's duplicate checks ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Member {
    Prop,
    AssignedProp,
    Method(MethodDefinitionKind),
}

/// The names of the parameter properties of the constructor among `elements`, in a module:
/// upstream's own stripping, a component's, declares no field for them.
fn parameter_properties<'b>(
    elements: impl Iterator<Item = &'b ClassElement<'b>>,
    unit: Unit,
) -> impl Iterator<Item = &'b str> {
    elements
        .filter(move |_| unit == Unit::Module)
        .filter_map(|element| match element {
            ClassElement::MethodDefinition(m) if m.kind == MethodDefinitionKind::Constructor => {
                Some(&m.value.params.items)
            }
            _ => None,
        })
        .flatten()
        .filter(|parameter| parameter.has_modifier())
        .filter_map(|parameter| parameter.pattern.get_binding_identifier())
        .map(|id| id.name.as_str())
}

/// Upstream `ClassBody`: the state fields of `body`.
///
/// # Errors
///
/// Upstream's `state_field_duplicate` and `duplicate_class_field`.
pub(super) fn class_fields(
    res: &Resolution,
    body: &ClassBody<'_>,
    unit: Unit,
) -> Result<ClassFields, Diagnostic> {
    let elements = || (body.body.iter()).filter(|element| !unit.erases_member(element));
    let mut private_ids: Vec<Cow<'_, str>> = elements()
        .filter_map(|element| match element {
            ClassElement::MethodDefinition(m) => m.key.private_name().map(|n| n.as_str().into()),
            ClassElement::PropertyDefinition(p) => p.key.private_name().map(|n| n.as_str().into()),
            _ => None,
        })
        .collect();
    let mut analysis = Analysis {
        res,
        fields: ClassFields::default(),
        // TypeScript's emit declares a field for each parameter property before the members.
        members: (parameter_properties(elements(), unit))
            .map(|name| (name.to_owned(), vec![Member::Prop]))
            .collect(),
    };
    let mut constructor = None;
    for element in elements() {
        match element {
            ClassElement::PropertyDefinition(p) if !p.key.is_computed() && !p.r#static => {
                analysis.handle(p.span, key_name(&p.key), p.value.as_ref(), false)?;
                let Some(name) = key_name(&p.key) else {
                    continue;
                };
                if analysis.members.contains_key(name.as_ref()) {
                    return duplicate_class_field(&name, node_span(&**p));
                }
                let member = if p.value.is_some() {
                    Member::AssignedProp
                } else {
                    Member::Prop
                };
                analysis.members.insert(name.into_owned(), vec![member]);
            }
            ClassElement::MethodDefinition(m) if m.kind == MethodDefinitionKind::Constructor => {
                constructor = Some(m);
            }
            ClassElement::MethodDefinition(m) if !m.key.is_computed() => {
                let Some(name) = key_name(&m.key) else {
                    continue;
                };
                let name = if m.r#static {
                    format!("@{name}")
                } else {
                    name.into_owned()
                };
                analysis.method(name, m.kind, node_span(&**m))?;
            }
            _ => {}
        }
    }
    if let Some(constructor) = constructor
        && let Some(body) = &constructor.value.body
    {
        for statement in &body.statements {
            let Statement::ExpressionStatement(s) = statement else {
                continue;
            };
            let Expression::AssignmentExpression(assign) = &s.expression else {
                continue;
            };
            if assign.operator != AssignmentOperator::Assign {
                continue;
            }
            let Some(member) = assign.left.as_member_expression() else {
                continue;
            };
            if !matches!(member.object(), Expression::ThisExpression(_)) {
                continue;
            }
            analysis.handle(assign.span, member_name(member), Some(&assign.right), true)?;
        }
    }
    let mut fields = analysis.fields;
    for field in &mut fields.fields {
        if field.is_private() {
            continue;
        }
        let mut key = crate::identity::sanitize_identifier(&field.name).into_owned();
        while private_ids.iter().any(|id| *id == key) {
            key.insert(0, '_');
        }
        field.key = key.as_str().into();
        private_ids.push(key.into());
    }
    if fields.iter().any(StateField::is_private) {
        let mut chained = ChainedReads::default();
        chained.visit_class_body(body);
        for field in fields.fields.iter_mut().filter(|f| f.is_private()) {
            if !chained.names.contains(&*field.key) {
                continue;
            }
            let mut getter = format!("_{}", field.key);
            while private_ids.iter().any(|id| *id == getter) {
                getter.insert(0, '_');
            }
            field.getter = Some(getter.as_str().into());
            private_ids.push(getter.into());
        }
    }
    Ok(fields)
}

/// The private names a class body reads where an earlier `?.` of the chain may skip the read; a
/// class inside has fields of its own.
#[derive(Default)]
struct ChainedReads {
    names: FxHashSet<Box<str>>,
    inside: bool,
}

impl<'a> Visit<'a> for ChainedReads {
    fn visit_class_body(&mut self, it: &ClassBody<'a>) {
        if !std::mem::replace(&mut self.inside, true) {
            walk::walk_class_body(self, it);
        }
    }

    fn visit_private_field_expression(&mut self, it: &PrivateFieldExpression<'a>) {
        if is_optional_chain(it) {
            self.names.insert(it.field.name.as_str().into());
        }
        walk::walk_private_field_expression(self, it);
    }
}

/// Upstream `is_optional_chain`: whether an earlier `?.` of the chain may skip this access.
pub(super) fn is_optional_chain(member: &PrivateFieldExpression<'_>) -> bool {
    if member.optional {
        return true;
    }
    let mut object = &member.object;
    loop {
        let (optional, next) = match object {
            Expression::StaticMemberExpression(m) => (m.optional, &m.object),
            Expression::ComputedMemberExpression(m) => (m.optional, &m.object),
            Expression::PrivateFieldExpression(m) => (m.optional, &m.object),
            Expression::CallExpression(call) => (call.optional, &call.callee),
            // The chain goes through the types upstream erases.
            Expression::TSNonNullExpression(e) => (false, &e.expression),
            _ => return false,
        };
        if optional {
            return true;
        }
        object = next;
    }
}

struct Analysis<'r> {
    res: &'r Resolution,
    fields: ClassFields,
    members: FxHashMap<String, Vec<Member>>,
}

impl Analysis<'_> {
    /// Upstream's `handle`: records the field `name` when `value` creates state.
    fn handle(
        &mut self,
        at: oxc_span::Span,
        name: Option<Cow<'_, str>>,
        value: Option<&Expression<'_>>,
        constructor: bool,
    ) -> Result<(), Diagnostic> {
        let Some(name) = name else {
            return Ok(());
        };
        // Upstream erases the types before it reads a rune.
        let rune = value.and_then(|v| self.res.rune(v.get_inner_expression()));
        let Some((rune, _)) = rune else {
            return Ok(());
        };
        if !is_state_rune(rune) && !is_derived_rune(rune) {
            return Ok(());
        }
        let span = document_span(at);
        if self.fields.by_name.contains_key(name.as_ref()) {
            return crate::lower::invalid(
                "state_field_duplicate",
                format!("`{name}` has already been declared on this class"),
                span,
            );
        }
        if let Some(members) = self.members.get(name.as_ref())
            && members.as_slice() != [Member::Prop]
        {
            return duplicate_class_field(&name, span);
        }
        let key = name.strip_prefix('#').unwrap_or_default().into();
        let name: Box<str> = name.into();
        self.fields
            .by_name
            .insert(name.clone(), self.fields.fields.len());
        self.fields.fields.push(StateField {
            name,
            rune,
            key,
            at,
            constructor,
            getter: None,
        });
        Ok(())
    }

    /// Upstream's duplicate checks of a method, getter or setter named `name`.
    fn method(
        &mut self,
        name: String,
        kind: MethodDefinitionKind,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some(members) = self.members.get_mut(&name) else {
            self.members.insert(name, vec![Member::Method(kind)]);
            return Ok(());
        };
        if members.contains(&Member::Method(kind))
            || members.contains(&Member::Prop)
            || members.contains(&Member::AssignedProp)
        {
            return duplicate_class_field(&name, span);
        }
        let pairs = match kind {
            MethodDefinitionKind::Get => {
                members.as_slice() == [Member::Method(MethodDefinitionKind::Set)]
            }
            MethodDefinitionKind::Set => {
                members.as_slice() == [Member::Method(MethodDefinitionKind::Get)]
            }
            _ => true,
        };
        if !pairs {
            return duplicate_class_field(&name, span);
        }
        members.push(Member::Method(kind));
        Ok(())
    }
}

fn duplicate_class_field<T>(name: &str, span: Span) -> Result<T, Diagnostic> {
    crate::lower::invalid(
        "duplicate_class_field",
        format!("`{name}` has already been declared"),
        span,
    )
}

/// Upstream `get_name` of a key: a name, `#name`, or a literal's value as a string.
pub(super) fn key_name<'k>(key: &'k PropertyKey<'_>) -> Option<Cow<'k, str>> {
    match key {
        PropertyKey::StaticIdentifier(id) => Some(id.name.as_str().into()),
        PropertyKey::PrivateIdentifier(id) => Some(format!("#{}", id.name).into()),
        PropertyKey::StaticStringLiteral(s) => Some(super::javascript::string_value(s.value)),
        PropertyKey::StaticNumericLiteral(n) if n.value.abs() < 1e21 => {
            Some(n.value.to_string().into())
        }
        PropertyKey::StaticBigIntLiteral(n) => Some(n.value.as_str().into()),
        key => key.as_expression().and_then(expression_name),
    }
}

/// Upstream `get_name` of a member's property, for `this.x`, `this.#x` and `this[<literal>]`.
pub(super) fn member_name<'k>(member: &'k MemberExpression<'_>) -> Option<Cow<'k, str>> {
    match member {
        MemberExpression::StaticMemberExpression(m) => Some(m.property.name.as_str().into()),
        MemberExpression::PrivateFieldExpression(m) => Some(format!("#{}", m.field.name).into()),
        MemberExpression::ComputedMemberExpression(m) => match &m.expression {
            Expression::Identifier(_) => None,
            e => expression_name(e),
        },
    }
}

/// `String(value)` of a literal, or an identifier's name.
fn expression_name<'k>(e: &'k Expression<'_>) -> Option<Cow<'k, str>> {
    match e {
        Expression::Identifier(id) => Some(id.name.as_str().into()),
        Expression::StringLiteral(s) => Some(super::javascript::string_value(s.value)),
        // Rust prints an integer below 1e21 as JavaScript does.
        Expression::NumericLiteral(n) if n.value.abs() < 1e21 => Some(n.value.to_string().into()),
        Expression::BigIntLiteral(n) => Some(n.value.as_str().into()),
        Expression::BooleanLiteral(l) => Some(if l.value { "true" } else { "false" }.into()),
        Expression::NullLiteral(_) => Some("null".into()),
        _ => None,
    }
}
