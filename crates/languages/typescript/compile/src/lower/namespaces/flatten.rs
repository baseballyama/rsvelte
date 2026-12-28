//! A declarator a namespace exports, flattened as TypeScript's emit flattens it
//! (`flattenDestructuringBinding`): each name is assigned to the namespace's object as it is
//! read, an array is read by index and its rest by `slice`, and a default is checked against
//! `void 0`.

use oxc_allocator::ArenaBox;
use oxc_ast::ast::{
    ArrayPattern, AssignmentOperator, AssignmentPattern, AssignmentTarget,
    AssignmentTargetMaybeDefault, AssignmentTargetProperty, AssignmentTargetRest, BinaryOperator,
    BindingPattern, BindingProperty, BindingRestElement, Expression, ObjectPattern, PropertyKey,
    SimpleAssignmentTarget,
};
use oxc_span::SPAN;

use crate::lower::Lowering;

/// Where the parts of a pattern are read from.
enum Source<'a> {
    /// A name, read again for each part.
    Name(&'a str),
    /// An expression for the one part the pattern reads.
    Once(Option<Expression<'a>>),
}

/// The assignments of one exported declaration, and the names it reads values through.
pub(super) struct Flattened<'a> {
    pub(super) assignments: Vec<Expression<'a>>,
    pub(super) temporaries: Vec<&'a str>,
}

impl<'a> Lowering<'a> {
    /// Assigns to the object `parameter` names each name `pattern` binds from `value`.
    pub(super) fn flatten(
        &mut self,
        pattern: BindingPattern<'a>,
        value: Expression<'a>,
        parameter: &'a str,
        out: &mut Flattened<'a>,
    ) {
        match pattern {
            BindingPattern::BindingIdentifier(id) => {
                let target = self.b.member(self.b.id(parameter), &id.name);
                out.assignments.push(self.b.assign_member(target, value));
            }
            BindingPattern::AssignmentPattern(assignment) => {
                let AssignmentPattern { left, right, .. } = assignment.unbox();
                let held = self.hold(value, out);
                let missing = self.b.binary(
                    self.b.id(held),
                    BinaryOperator::StrictEquality,
                    self.b.void0(),
                );
                let mut value = self.b.conditional(missing, right, self.b.id(held));
                // TypeScript names the defaulted value before a nested pattern reads it.
                if !left.is_binding_identifier() {
                    let named = self.hold(value, out);
                    value = self.b.id(named);
                }
                self.flatten(left, value, parameter, out);
            }
            BindingPattern::ArrayPattern(array) => {
                let ArrayPattern { elements, rest, .. } = array.unbox();
                let reads = (elements.iter()).filter(|e| !e.is_elision()).count()
                    + usize::from(rest.is_some());
                let mut source = self.source(value, reads, out);
                let mut index = 0_u32;
                for element in elements {
                    let at = index;
                    index += 1;
                    if element.is_elision() {
                        continue;
                    }
                    let read = self
                        .b
                        .computed(self.read(&mut source), self.b.number(f64::from(at)));
                    self.flatten(element.into_binding_pattern(), read, parameter, out);
                }
                if let Some(rest) = rest {
                    let slice = self.b.member(self.read(&mut source), "slice");
                    let read = self.b.call(slice, [self.b.number(f64::from(index))]);
                    self.flatten(rest.unbox().argument, read, parameter, out);
                }
            }
            BindingPattern::ObjectPattern(object) => {
                let ObjectPattern {
                    properties, rest, ..
                } = object.unbox();
                if let Some(rest) = rest {
                    return self.flatten_with_rest(properties, rest, value, parameter, out);
                }
                let mut source = self.source(value, properties.len(), out);
                for property in properties {
                    let object = self.read(&mut source);
                    let read = self.read_key(object, property.key, out);
                    self.flatten(property.value, read, parameter, out);
                }
            }
        }
    }

    /// An object pattern with a rest, read in one destructuring so that the rest leaves out each
    /// key once: `({ a: _b, ..._c } = o)`, then each property's own pattern from its name and the
    /// rest last.
    fn flatten_with_rest(
        &mut self,
        properties: oxc_allocator::ArenaVec<'a, BindingProperty<'a>>,
        rest: ArenaBox<'a, BindingRestElement<'a>>,
        value: Expression<'a>,
        parameter: &'a str,
        out: &mut Flattened<'a>,
    ) {
        let rest_argument = rest.unbox().argument;
        let mut targets = Vec::new();
        let mut held = Vec::new();
        for property in properties {
            let name = self.temporary(out);
            let target =
                SimpleAssignmentTarget::new_assignment_target_identifier(SPAN, name, &self.b);
            let target = AssignmentTargetMaybeDefault::from(AssignmentTarget::from(target));
            targets.push(
                AssignmentTargetProperty::new_assignment_target_property_property(
                    SPAN,
                    property.key,
                    target,
                    &self.b,
                ),
            );
            held.push((property.value, name));
        }
        let rest_name = self.temporary(out);
        let rest =
            SimpleAssignmentTarget::new_assignment_target_identifier(SPAN, rest_name, &self.b);
        let rest = AssignmentTarget::from(rest);
        let rest = ArenaBox::new_in(AssignmentTargetRest::new(SPAN, rest, &self.b), &self.b);
        let pattern = AssignmentTarget::new_object_assignment_target(
            SPAN,
            self.b.vec(targets),
            Some(rest),
            &self.b,
        );
        let assignment = self.b.assign(AssignmentOperator::Assign, pattern, value);
        out.assignments.push(self.b.parenthesized(assignment));
        for (pattern, name) in held {
            self.flatten(pattern, self.b.id(name), parameter, out);
        }
        // Assigned last, as TypeScript assigns what its `__rest` returns.
        self.flatten(rest_argument, self.b.id(rest_name), parameter, out);
    }

    /// What `object[key]` reads, as `object.key` where the key is a name; a computed key that
    /// is neither a name nor a literal is read into a name first, as TypeScript does.
    fn read_key(
        &mut self,
        object: Expression<'a>,
        key: PropertyKey<'a>,
        out: &mut Flattened<'a>,
    ) -> Expression<'a> {
        match key {
            PropertyKey::StaticIdentifier(name) => self.b.member(object, &name.name),
            key => {
                let key = self.b.key_expression(key);
                let key = if key.is_literal() || key.is_identifier_reference() {
                    key
                } else {
                    let held = self.hold(key, out);
                    self.b.id(held)
                };
                self.b.computed(object, key)
            }
        }
    }

    /// Where to read the `reads` parts of `value` from: its own name, the expression itself
    /// for one part, or a new name it is assigned to first, as TypeScript decides.
    fn source(
        &mut self,
        value: Expression<'a>,
        reads: usize,
        out: &mut Flattened<'a>,
    ) -> Source<'a> {
        if reads == 0 {
            // Nothing reads it, but TypeScript still assigns it to a new name.
            let name = self.temporary(out);
            out.assignments.push(self.b.assign_name(name, value));
            return Source::Once(None);
        }
        if let Expression::Identifier(name) = &value {
            return Source::Name(self.b.str(&name.name));
        }
        match reads {
            1 => Source::Once(Some(value)),
            _ => Source::Name(self.hold(value, out)),
        }
    }

    fn read(&self, source: &mut Source<'a>) -> Expression<'a> {
        match source {
            Source::Name(name) => self.b.id(name),
            Source::Once(value) => value.take().expect("a source of one part is read once"),
        }
    }

    /// A name for `value`: its own where it is one, or a new one it is assigned to.
    fn hold(&mut self, value: Expression<'a>, out: &mut Flattened<'a>) -> &'a str {
        if let Expression::Identifier(name) = &value {
            return self.b.str(&name.name);
        }
        let name = self.temporary(out);
        out.assignments.push(self.b.assign_name(name, value));
        name
    }

    fn temporary(&mut self, out: &mut Flattened<'a>) -> &'a str {
        let name = self.b.str(&self.census.temporary());
        out.temporaries.push(name);
        name
    }
}

#[cfg(test)]
mod tests;
