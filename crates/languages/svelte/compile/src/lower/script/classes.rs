//! Upstream's `ClassBody`, and the reads and writes of a class's state fields: a public field
//! keeps its signal in a private one behind a getter and a setter.

use oxc_allocator::{CloneIn, GetAllocator, TakeIn, Vec as ArenaVec};
use oxc_ast::ast::{
    ArrowFunctionExpression, AssignmentOperator, AssignmentTarget, ChainElement, ClassBody,
    ClassElement, Expression, Function, MethodDefinition, MethodDefinitionKind,
    MethodDefinitionType, ObjectMethodKind, PrivateFieldExpression, PrivateIdentifier,
    PropertyDefinitionType, PropertyKey, SimpleAssignmentTarget, Statement, UpdateOperator,
};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_span::{GetSpan, SPAN};
use oxc_syntax::scope::ScopeFlags;
use rsvelte_svelte_semantic::resolve::{derives_expression, proxies};

use super::ScriptRewrite;
use super::declarators::{RuneStorage, rune_value};
use super::writes::assignment_value;
use crate::input::Target;
use crate::lower::builder::Runtime;
use crate::lower::class_fields::{
    ClassFields, StateField, class_fields, is_optional_chain, key_name, member_name,
};
use crate::lower::javascript::into_without_typescript;
use crate::lower::validation::Unit;

/// The state fields of the classes the rewrite is inside, innermost last.
pub(in crate::lower) struct Classes {
    stack: Vec<ClassFields>,
    /// Upstream's `in_constructor`: the constructor's own body reads a state field's `v`
    /// directly, and so does the value of a state field it declares.
    in_constructor: bool,
    /// The next function is a constructor's.
    constructor_next: bool,
    /// What erases the script's types before upstream analyzes its classes.
    unit: Unit,
    /// The name of each class the rewrite is inside, which a development build names its state
    /// fields' signals after.
    names: Vec<Option<String>>,
}

impl Classes {
    pub(super) const fn new(unit: Unit) -> Self {
        Self {
            stack: Vec::new(),
            in_constructor: false,
            constructor_next: false,
            unit,
            names: Vec::new(),
        }
    }
}

impl<'o> ScriptRewrite<'_, 'o> {
    pub(super) fn class(&mut self, it: &mut oxc_ast::ast::Class<'o>) {
        let name = it.id.as_ref().map(|id| id.name.to_string());
        self.classes.names.push(name);
        walk_mut::walk_class(self, it);
        self.classes.names.pop();
    }

    /// What a development build names the signal of `field`: `Class.field`.
    fn field_label(&self, field: &StateField) -> Option<String> {
        (self.dev && self.target == Target::Client).then(|| {
            let class = self.classes.names.last().and_then(Option::as_deref);
            format!("{}.{}", class.unwrap_or("[class]"), field.name)
        })
    }

    /// Upstream's `visit_function`: only a constructor's own body is in the constructor.
    pub(super) fn class_function(&mut self, it: &mut Function<'o>, flags: ScopeFlags) {
        let constructor = std::mem::take(&mut self.classes.constructor_next);
        let previous = std::mem::replace(&mut self.classes.in_constructor, constructor);
        walk_mut::walk_function(self, it, flags);
        self.classes.in_constructor = previous;
    }

    pub(super) fn class_arrow(&mut self, it: &mut ArrowFunctionExpression<'o>) {
        let previous = std::mem::replace(&mut self.classes.in_constructor, false);
        walk_mut::walk_arrow_function_expression(self, it);
        self.classes.in_constructor = previous;
    }

    pub(super) fn class_method(&mut self, it: &mut MethodDefinition<'o>) {
        self.classes.constructor_next = it.kind == MethodDefinitionKind::Constructor;
        walk_mut::walk_method_definition(self, it);
    }

    fn field(&self, name: &str) -> Option<&StateField> {
        self.classes.stack.last()?.get(name)
    }

    /// Upstream `ClassBody`: each state field becomes its signal and, when public, accessors.
    pub(super) fn class_body(&mut self, body: &mut ClassBody<'o>) {
        // Validation has raised the errors this analysis finds.
        let fields = class_fields(self.res, body, self.classes.unit).unwrap_or_default();
        if fields.is_empty() {
            self.classes.stack.push(fields);
            walk_mut::walk_class_body(self, body);
            self.classes.stack.pop();
            return;
        }
        let b = self.b;
        let elements = body.body.take_in(b);
        let mut out = ArenaVec::with_capacity_in(elements.len() + 3 * fields.len(), b);
        if self.target == Target::Client {
            out.extend(fields.iter().filter_map(|field| {
                let read = b.runtime("get", [this_private(b, &field.key)]);
                Some(method(
                    b,
                    MethodDefinitionKind::Get,
                    PropertyKey::new_private_identifier(SPAN, b.str(field.getter.as_ref()?), b),
                    b.parameters([]),
                    b.return_(Some(read)),
                ))
            }));
        }
        // The fields the constructor declares get their signal and accessors first.
        for field in fields.iter() {
            if field.constructor
                && !field.is_private()
                && (self.target == Target::Client || !field.is_state())
            {
                out.push(private_field(b, &field.key, None));
                out.extend(self.accessors(field, b.key(&field.name), b.key(&field.name)));
            }
        }
        self.classes.stack.push(fields);
        for mut element in elements {
            let field = match &element {
                ClassElement::PropertyDefinition(p)
                    if !p.r#static || p.key.is_private_identifier() =>
                {
                    key_name(&p.key).and_then(|name| self.field(&name)).cloned()
                }
                _ => None,
            };
            let (Some(field), ClassElement::PropertyDefinition(p)) = (field, &mut element) else {
                self.visit_class_element(&mut element);
                out.push(element);
                continue;
            };
            let declares = field.at == p.span;
            if field.is_private() || (declares && self.target == Target::Server && field.is_state())
            {
                if declares {
                    let label = self.field_label(&field);
                    p.value =
                        (p.value.take()).and_then(|v| self.field_value(v, true, label.as_deref()));
                } else if let Some(value) = &mut p.value {
                    self.visit_expression(value);
                }
                out.push(element);
            } else if declares {
                let label = self.field_label(&field);
                let value =
                    (p.value.take()).and_then(|v| self.field_value(v, true, label.as_deref()));
                out.push(private_field(b, &field.key, value));
                let key = p.key.clone_in_with_semantic_ids(b.allocator());
                let setter = match self.target {
                    Target::Client => p.key.take_in(b),
                    Target::Server => b.key(&field.name),
                };
                out.extend(self.accessors(&field, key, setter));
            } else if self.target == Target::Server && field.is_state() {
                // Upstream drops another definition of a field the constructor declares, but
                // the server keeps a plain state field as it is.
                self.visit_class_element(&mut element);
                out.push(element);
            }
        }
        self.classes.stack.pop();
        body.body = out;
    }

    /// The value of the rune call `value` that declares a state field; on the server, `None`
    /// for a field `$state()` leaves without one.
    fn field_value(
        &mut self,
        value: Expression<'o>,
        definition: bool,
        label: Option<&str>,
    ) -> Option<Expression<'o>> {
        let b = self.b;
        let Some((rune, argument)) = self.res.rune(value.get_inner_expression()) else {
            let mut value = value;
            self.visit_expression(&mut value);
            return Some(value);
        };
        // Upstream decides on the argument as written.
        let proxy = proxies(rune)
            && argument.is_some_and(|a| self.res.should_proxy(a.get_inner_expression()));
        let Expression::CallExpression(mut call) = into_without_typescript(value) else {
            unreachable!("a rune is a call")
        };
        let mut argument = (call.arguments.first_mut())
            .map(|a| into_without_typescript(a.take_in(b).into_expression()));
        if definition && argument.is_none() && self.target == Target::Server {
            return None;
        }
        if let Some(argument) = &mut argument {
            if derives_expression(rune) {
                self.outside_async(|rw| rw.visit_expression(argument));
            } else {
                self.visit_expression(argument);
            }
        }
        // A field's initializer may name what is declared after the class.
        let storage = RuneStorage {
            proxy,
            signal: true,
            keeps: false,
        };
        Some(rune_value(
            self,
            rune,
            call.callee.span(),
            argument,
            storage,
            label,
        ))
    }

    /// The getter and the setter of a public state field: on the client they read and write
    /// its signal, on the server they call its derived.
    fn accessors(
        &self,
        field: &StateField,
        getter: PropertyKey<'o>,
        setter: PropertyKey<'o>,
    ) -> [ClassElement<'o>; 2] {
        let b = self.b;
        let signal = || this_private(b, &field.key);
        let (read, parameter, write) = match self.target {
            Target::Client => {
                let mut arguments = vec![signal(), b.id("value")];
                if proxies(field.rune) {
                    arguments.push(b.boolean(true));
                }
                let write = b.statement(b.runtime("set", arguments));
                (b.runtime("get", [signal()]), "value", write)
            }
            Target::Server => {
                let write = b.return_(Some(b.call(signal(), [b.id("$$value")])));
                (b.call(signal(), []), "$$value", write)
            }
        };
        [
            method(
                b,
                MethodDefinitionKind::Get,
                getter,
                b.parameters([]),
                b.return_(Some(read)),
            ),
            method(
                b,
                MethodDefinitionKind::Set,
                setter,
                b.parameters([parameter]),
                write,
            ),
        ]
    }

    /// Upstream `MemberExpression`: a read of a private state field reads its signal, or on the
    /// server calls its derived.
    pub(super) fn class_read(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        let Expression::PrivateFieldExpression(member) = it else {
            return None;
        };
        let read = self.field_read(member)?;
        self.visit_expression(&mut member.object);
        let b = self.b;
        Some(match read {
            FieldRead::Value => b.member(it.take_in(b), "v"),
            FieldRead::Getter(name) => {
                member.field.name = name.into();
                it.take_in(b)
            }
            FieldRead::Signal => b.runtime("get", [it.take_in(b)]),
            FieldRead::Call => b.call(it.take_in(b), []),
        })
    }

    /// [`Self::class_read`] of the member that ends an optional chain, which its read joins.
    pub(super) fn class_chain_end(&mut self, it: &mut ChainElement<'o>) -> bool {
        let ChainElement::PrivateFieldExpression(member) = it else {
            return false;
        };
        let Some(read) = self.field_read(member) else {
            return false;
        };
        self.visit_expression(&mut member.object);
        let b = self.b;
        let wrapped = match read {
            FieldRead::Getter(name) => {
                member.field.name = name.into();
                return true;
            }
            FieldRead::Value => b.member(
                Expression::PrivateFieldExpression(member.take_in_box(b)),
                "v",
            ),
            FieldRead::Call => b.call(
                Expression::PrivateFieldExpression(member.take_in_box(b)),
                [],
            ),
            FieldRead::Signal => unreachable!("a chained read has a getter"),
        };
        *it = match wrapped {
            Expression::StaticMemberExpression(e) => ChainElement::StaticMemberExpression(e),
            Expression::CallExpression(e) => ChainElement::CallExpression(e),
            _ => unreachable!("a member or a call"),
        };
        true
    }

    /// How a read of `member` reads the state field it names, if it names one.
    fn field_read(&self, member: &PrivateFieldExpression<'o>) -> Option<FieldRead<'o>> {
        let field = self.field(&format!("#{}", member.field.name))?;
        match self.target {
            Target::Client if self.classes.in_constructor && field.is_state() => {
                Some(FieldRead::Value)
            }
            Target::Client => Some(match &field.getter {
                Some(getter) if is_optional_chain(member) => FieldRead::Getter(self.b.str(getter)),
                _ => FieldRead::Signal,
            }),
            Target::Server => (!field.is_state()).then_some(FieldRead::Call),
        }
    }

    /// Upstream's assignments to a state field: the constructor's declaration of one, and a
    /// write to a private one.
    pub(super) fn class_assign(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        let Expression::AssignmentExpression(assign) = it else {
            return None;
        };
        let member = assign.left.as_member_expression()?;
        let field = self.field(&member_name(member)?)?.clone();
        let b = self.b;
        if field.constructor && field.at == assign.span {
            let previous = self.classes.in_constructor;
            self.classes.in_constructor = self.target == Target::Client && field.is_state();
            let label = self.field_label(&field);
            let value = self.field_value(assign.right.take_in(b), false, label.as_deref());
            self.classes.in_constructor = previous;
            // The server keeps a state field as written.
            let keeps = self.target == Target::Server && field.is_state();
            let target = if keeps {
                assign.left.take_in(b)
            } else {
                private_target(b, &field.key)
            };
            return Some(b.assign(assign.operator, target, value?));
        }
        let AssignmentTarget::PrivateFieldExpression(private) = &mut assign.left else {
            return None;
        };
        // The server calls a private derived with its new value, and writes the rest as written.
        if self.target == Target::Server && field.is_state() {
            return None;
        }
        self.visit_expression(&mut private.object);
        let target = Expression::PrivateFieldExpression(private.take_in_box(b));
        let mut value = assign.right.take_in(b);
        self.visit_expression(&mut value);
        Some(self.field_assignment(&field, assign.operator, target, value))
    }

    /// Upstream `visit_private_assignment` of the visited `value` to the field `target`, whose
    /// receiver is visited.
    fn field_assignment(
        &self,
        field: &StateField,
        operator: AssignmentOperator,
        target: Expression<'o>,
        value: Expression<'o>,
    ) -> Expression<'o> {
        let b = self.b;
        let logical = operator.to_logical_operator();
        let proxy = proxies(field.rune)
            && self.target == Target::Client
            && (operator == AssignmentOperator::Assign || logical.is_some())
            && self.res.should_proxy(&value);
        let read = |target| match self.target {
            Target::Client => b.runtime("get", [target]),
            Target::Server => b.call(target, []),
        };
        let write = |target, value, proxy: bool| match self.target {
            Target::Client => b.runtime(
                "set",
                [target, value]
                    .into_iter()
                    .chain(proxy.then(|| b.boolean(true))),
            ),
            Target::Server => b.call(target, [value]),
        };
        if operator == AssignmentOperator::Assign {
            return write(target, value, proxy);
        }
        let plain_receiver = matches!(&target, Expression::PrivateFieldExpression(m)
            if matches!(m.object, Expression::ThisExpression(_) | Expression::Identifier(_)));
        if plain_receiver {
            let current = read(target.clone_in_with_semantic_ids(b.allocator()));
            return match logical {
                Some(logical) => b.logical(current, logical, write(target, value, proxy)),
                None => write(
                    target,
                    assignment_value(b, operator, Some(current), value),
                    false,
                ),
            };
        }
        // A complex receiver runs once, and the operator still decides whether `value` runs.
        let source = || b.member(b.this(), "source");
        let accessors = b.object([
            b.init("source", target),
            b.accessor(
                ObjectMethodKind::Get,
                "value",
                b.parameters([]),
                [b.return_(Some(read(source())))],
            ),
            b.accessor(
                ObjectMethodKind::Set,
                "value",
                b.parameters(["$$value"]),
                [b.statement(write(source(), b.id("$$value"), false))],
            ),
        ]);
        let value = if proxy {
            b.runtime("proxy", [value])
        } else {
            value
        };
        let member = b.member(accessors, "value").into_member_expression();
        b.assign(operator, SimpleAssignmentTarget::from(member).into(), value)
    }

    /// Upstream `UpdateExpression` of a private state field.
    pub(super) fn class_update(&mut self, it: &mut Expression<'o>) -> Option<Expression<'o>> {
        let Expression::UpdateExpression(update) = it else {
            return None;
        };
        let SimpleAssignmentTarget::PrivateFieldExpression(member) = &mut update.argument else {
            return None;
        };
        let state = self.field(&format!("#{}", member.field.name))?.is_state();
        if self.target == Target::Server && state {
            return None;
        }
        self.visit_expression(&mut member.object);
        let b = self.b;
        let mut arguments = vec![Expression::PrivateFieldExpression(member.take_in_box(b))];
        if update.operator == UpdateOperator::Decrement {
            arguments.push(b.number(-1.0));
        }
        let name = match (self.target, update.prefix) {
            (Target::Client, true) => "update_pre",
            (Target::Client, false) => "update",
            (Target::Server, true) => "update_derived_pre",
            (Target::Server, false) => "update_derived",
        };
        Some(b.runtime(name, arguments))
    }
}

/// How a read of a private state field reads it.
enum FieldRead<'o> {
    /// The signal's own value, in the constructor.
    Value,
    /// The private getter an optional chain reads the field through.
    Getter(&'o str),
    Signal,
    /// The server's derived.
    Call,
}

/// `this.#key`.
fn this_private<'o>(b: &crate::lower::Builder<'o>, key: &str) -> Expression<'o> {
    Expression::new_private_field_expression(
        SPAN,
        b.this(),
        PrivateIdentifier::new(SPAN, b.str(key), b),
        false,
        b,
    )
}

fn private_target<'o>(b: &crate::lower::Builder<'o>, key: &str) -> AssignmentTarget<'o> {
    SimpleAssignmentTarget::from(this_private(b, key).into_member_expression()).into()
}

/// `#key = value;`
fn private_field<'o>(
    b: &crate::lower::Builder<'o>,
    key: &str,
    value: Option<Expression<'o>>,
) -> ClassElement<'o> {
    ClassElement::new_property_definition(
        SPAN,
        PropertyDefinitionType::PropertyDefinition,
        b.vec([]),
        PropertyKey::new_private_identifier(SPAN, b.str(key), b),
        None,
        value,
        false,
        false,
        false,
        false,
        false,
        false,
        None,
        b,
    )
}

fn method<'o>(
    b: &crate::lower::Builder<'o>,
    kind: MethodDefinitionKind,
    key: PropertyKey<'o>,
    parameters: oxc_allocator::Box<'o, oxc_ast::ast::FormalParameters<'o>>,
    body: Statement<'o>,
) -> ClassElement<'o> {
    let Expression::FunctionExpression(function) =
        b.function_expression(None, parameters, [body], false)
    else {
        unreachable!("a function expression")
    };
    ClassElement::new_method_definition(
        SPAN,
        MethodDefinitionType::MethodDefinition,
        b.vec([]),
        key,
        function,
        kind,
        false,
        false,
        false,
        None,
        b,
    )
}
