//! The arrays of a pattern a namespace exports, read as TypeScript's emit reads them: by index,
//! and a rest by `slice`, where a destructuring would iterate.

use oxc_allocator::TakeIn;
use oxc_ast::ast::{
    ArrayPattern, ArrayPatternElement, AssignmentPattern, BinaryOperator, BindingPattern,
    BindingProperty, Expression, PropertyKey, VariableDeclarator,
};
use oxc_span::SPAN;

use crate::lower::Lowering;

/// Whether `pattern` holds an array pattern, which a destructuring reads by iterating.
pub(in crate::lower) fn holds_array(pattern: &BindingPattern<'_>) -> bool {
    finds(pattern, |_| true)
}

/// Whether [`Lowering::indexed_declarators`] can read `pattern` in TypeScript's order: an object
/// whose rest leaves out a key read apart, for an array with a rest under it, cannot.
pub(super) fn reads_in_order(pattern: &BindingPattern<'_>) -> bool {
    match pattern {
        BindingPattern::BindingIdentifier(_) => true,
        BindingPattern::ArrayPattern(array) => {
            (array.elements.iter())
                .filter_map(ArrayPatternElement::as_binding_pattern)
                .all(reads_in_order)
                && (array.rest.as_ref()).is_none_or(|rest| reads_in_order(&rest.argument))
        }
        BindingPattern::ObjectPattern(object) => {
            let split = (object.properties.iter()).any(|property| holds_rest(&property.value));
            !(split && object.rest.is_some())
                && (object.properties.iter()).all(|property| reads_in_order(&property.value))
        }
        BindingPattern::AssignmentPattern(assignment) => reads_in_order(&assignment.left),
    }
}

/// Whether `pattern` holds an array pattern with a rest, which no object pattern can read.
pub(in crate::lower) fn holds_rest(pattern: &BindingPattern<'_>) -> bool {
    finds(pattern, |array| array.rest.is_some())
}

fn finds(pattern: &BindingPattern<'_>, wanted: fn(&ArrayPattern<'_>) -> bool) -> bool {
    match pattern {
        BindingPattern::BindingIdentifier(_) => false,
        BindingPattern::ArrayPattern(array) => {
            wanted(array)
                || (array.elements.iter())
                    .filter_map(ArrayPatternElement::as_binding_pattern)
                    .any(|element| finds(element, wanted))
        }
        BindingPattern::ObjectPattern(object) => {
            (object.properties.iter()).any(|property| finds(&property.value, wanted))
        }
        BindingPattern::AssignmentPattern(assignment) => finds(&assignment.left, wanted),
    }
}

impl<'a> Lowering<'a> {
    /// Declarators that bind what `pattern` binds from `init`, each array read by index.
    pub(super) fn indexed_declarators(
        &mut self,
        pattern: BindingPattern<'a>,
        init: Expression<'a>,
        out: &mut Vec<VariableDeclarator<'a>>,
    ) {
        if !holds_rest(&pattern) {
            let id = self.indexed(pattern);
            out.push(VariableDeclarator::new(
                SPAN,
                id,
                None,
                Some(init),
                false,
                &self.b,
            ));
            return;
        }
        match pattern {
            BindingPattern::AssignmentPattern(assignment) => {
                let AssignmentPattern { left, right, .. } = assignment.unbox();
                let value = self.held(init, out);
                let missing = self.b.binary(
                    self.b.id(value),
                    BinaryOperator::StrictEquality,
                    self.b.void0(),
                );
                let init = self.b.conditional(missing, right, self.b.id(value));
                self.indexed_declarators(left, init, out);
            }
            BindingPattern::ArrayPattern(array) => {
                let ArrayPattern { elements, rest, .. } = array.unbox();
                let value = self.held(init, out);
                let mut group = Vec::new();
                let mut index = 0_u32;
                for element in elements {
                    let at = index;
                    index += 1;
                    if element.is_elision() {
                        continue;
                    }
                    let element = element.into_binding_pattern();
                    if holds_rest(&element) {
                        self.group(value, &mut group, out);
                        let read = self
                            .b
                            .computed(self.b.id(value), self.b.number(f64::from(at)));
                        self.indexed_declarators(element, read, out);
                    } else {
                        group.push(self.indexed_property(at, element));
                    }
                }
                self.group(value, &mut group, out);
                if let Some(rest) = rest {
                    let slice = self.b.member(self.b.id(value), "slice");
                    let read = self.b.call(slice, [self.b.number(f64::from(index))]);
                    self.indexed_declarators(rest.unbox().argument, read, out);
                }
            }
            BindingPattern::ObjectPattern(object) => {
                // Split at each property that needs its own declarators, so each reads in order;
                // the caller keeps an object with a rest whole, see `reads_in_order`.
                debug_assert!(object.rest.is_none(), "an object with a rest stays whole");
                let value = self.held(init, out);
                let mut group = Vec::new();
                for mut property in object.unbox().properties {
                    if !holds_rest(&property.value) {
                        let pattern = property.value.take_in(&self.b);
                        property.value = self.indexed(pattern);
                        group.push(property);
                        continue;
                    }
                    self.group(value, &mut group, out);
                    let read = match property.key {
                        PropertyKey::StaticIdentifier(name) => {
                            self.b.member(self.b.id(value), &name.name)
                        }
                        key => self
                            .b
                            .computed(self.b.id(value), self.b.key_expression(key)),
                    };
                    self.indexed_declarators(property.value, read, out);
                }
                self.group(value, &mut group, out);
            }
            BindingPattern::BindingIdentifier(_) => unreachable!("a name holds no rest"),
        }
    }

    /// `pattern` with each array pattern, which holds no rest, as an object pattern of indexes.
    fn indexed(&self, pattern: BindingPattern<'a>) -> BindingPattern<'a> {
        match pattern {
            BindingPattern::ArrayPattern(array) => {
                let ArrayPattern { span, elements, .. } = array.unbox();
                let mut properties = Vec::new();
                for (at, element) in (0_u32..).zip(elements) {
                    if !element.is_elision() {
                        properties.push(self.indexed_property(at, element.into_binding_pattern()));
                    }
                }
                BindingPattern::new_object_pattern(span, self.b.vec(properties), None, &self.b)
            }
            BindingPattern::ObjectPattern(mut object) => {
                for property in &mut object.properties {
                    let value = property.value.take_in(&self.b);
                    property.value = self.indexed(value);
                }
                BindingPattern::ObjectPattern(object)
            }
            BindingPattern::AssignmentPattern(mut assignment) => {
                let left = assignment.left.take_in(&self.b);
                assignment.left = self.indexed(left);
                BindingPattern::AssignmentPattern(assignment)
            }
            name @ BindingPattern::BindingIdentifier(_) => name,
        }
    }

    fn indexed_property(&self, at: u32, element: BindingPattern<'a>) -> BindingProperty<'a> {
        let key = PropertyKey::new_static_numeric_literal(SPAN, f64::from(at), None, &self.b);
        BindingProperty::new(SPAN, key, self.indexed(element), false, &self.b)
    }

    /// Declares the properties gathered in `group`, read from `value`.
    fn group(
        &self,
        value: &'a str,
        group: &mut Vec<BindingProperty<'a>>,
        out: &mut Vec<VariableDeclarator<'a>>,
    ) {
        if group.is_empty() {
            return;
        }
        let id =
            BindingPattern::new_object_pattern(SPAN, self.b.vec(group.drain(..)), None, &self.b);
        out.push(VariableDeclarator::new(
            SPAN,
            id,
            None,
            Some(self.b.id(value)),
            false,
            &self.b,
        ));
    }

    /// A name for `init`: its own where it is one, as TypeScript reads a name again, or a new one.
    fn held(&mut self, init: Expression<'a>, out: &mut Vec<VariableDeclarator<'a>>) -> &'a str {
        if let Expression::Identifier(name) = &init {
            return self.b.str(&name.name);
        }
        let name = self.temporary();
        let id = BindingPattern::new_binding_identifier(SPAN, name, &self.b);
        out.push(VariableDeclarator::new(
            SPAN,
            id,
            None,
            Some(init),
            false,
            &self.b,
        ));
        name
    }

    fn temporary(&mut self) -> &'a str {
        let name = self.census.temporary();
        self.b.str(&name)
    }
}
