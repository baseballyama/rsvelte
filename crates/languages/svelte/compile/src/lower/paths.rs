//! Upstream's `extract_paths`: each name a destructuring pattern binds, with the expression that
//! reads it from the destructured value. Snippet parameters, `{#each}` contexts and destructured
//! `$state` and `$derived` share it.

use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{
    ArrayPatternElement, BindingIdentifier, BindingPattern, BindingProperty, BindingRestElement,
    Expression, PropertyKey,
};

use super::Builder;
use super::builder::Runtime;
use super::javascript::{is_simple_expression_in, literal_key_name};

/// What a temporary of a pattern holds, which decides its name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Temporary {
    /// The array an array pattern reads its elements from.
    Array,
    /// The one evaluation of a default value that an object pattern destructures.
    Object,
}

/// What a caller of [`Paths`] decides: how its script reads the pattern's own expressions, and
/// how it declares what the pattern needs and binds.
pub(super) trait Destructure<'a, 'o> {
    /// Upstream's `extract_paths_in_order`: a temporary is declared between the names around it,
    /// so an object pattern's default value may read an earlier name and still run once.
    const IN_ORDER: bool;

    /// A key or a default value of the pattern, rewritten as the caller's script reads it.
    fn rewrite(&mut self, e: &'a Expression<'a>) -> Expression<'o>;

    /// A fresh name for a temporary.
    fn temporary_name(&mut self, kind: Temporary) -> String;

    /// Declares `value` as `name`, which upstream calls an insert, and returns how a path reads
    /// it.
    fn temporary(&mut self, name: &str, value: Expression<'o>) -> Expression<'o>;

    /// Declares a name the pattern binds, which only then gets its transform.
    fn path(&mut self, path: Path<'a, 'o>);

    /// How many pairs of parentheses upstream keeps around `e`, which make it no simple value.
    fn parentheses(&self, _e: &Expression<'_>) -> u8 {
        0
    }

    /// Whether `object.key` reads `$$props` instead, as upstream reads a rest prop's member.
    fn reads_props(&self, _object: &Expression<'o>, _key: &str) -> bool {
        false
    }
}

pub(super) struct Path<'a, 'o> {
    pub binding: &'a BindingIdentifier<'a>,
    pub value: Expression<'o>,
    /// A default value applies to it.
    pub default: bool,
}

pub(super) struct Paths<'b, 'o, D> {
    b: &'b Builder<'o>,
    hooks: D,
    /// The names of the pattern's temporaries, last first: upstream names every one before it
    /// visits a default value.
    reserved: Vec<String>,
}

impl<'a, 'b, 'o, D: Destructure<'a, 'o>> Paths<'b, 'o, D> {
    pub(super) const fn new(b: &'b Builder<'o>, hooks: D) -> Self {
        Self {
            b,
            hooks,
            reserved: Vec::new(),
        }
    }

    /// Declares what `pattern` binds, read from `value`, in source order.
    pub(super) fn extract(&mut self, pattern: &'a BindingPattern<'a>, value: Expression<'o>) {
        self.reserve(|kinds| temporaries(pattern, kinds));
        self.pattern(pattern, value, false);
    }

    /// [`Self::extract`] of `pattern = fallback`.
    pub(super) fn extract_with_default(
        &mut self,
        pattern: &'a BindingPattern<'a>,
        fallback: &'a Expression<'a>,
        value: Expression<'o>,
    ) {
        self.reserve(|kinds| temporaries_with_default(pattern, kinds));
        self.with_default(pattern, fallback, value);
    }

    fn reserve(&mut self, list: impl FnOnce(&mut Vec<Temporary>)) {
        let mut kinds = Vec::new();
        list(&mut kinds);
        self.reserved = (kinds.into_iter())
            .filter(|&kind| D::IN_ORDER || kind == Temporary::Array)
            .map(|kind| self.hooks.temporary_name(kind))
            .collect();
        self.reserved.reverse();
    }

    fn temporary(&mut self, value: Expression<'o>) -> Expression<'o> {
        let name = self
            .reserved
            .pop()
            .expect("each temporary of the pattern has a reserved name");
        self.hooks.temporary(&name, value)
    }

    fn pattern(&mut self, pattern: &'a BindingPattern<'a>, value: Expression<'o>, default: bool) {
        match pattern {
            BindingPattern::BindingIdentifier(binding) => self.hooks.path(Path {
                binding,
                value,
                default,
            }),
            BindingPattern::ObjectPattern(object) => {
                self.object(&object.properties, object.rest.as_deref(), value, default);
            }
            BindingPattern::ArrayPattern(array) => {
                self.array(&array.elements, array.rest.as_deref(), value, default);
            }
            BindingPattern::AssignmentPattern(assignment) => {
                self.with_default(&assignment.left, &assignment.right, value);
            }
        }
    }

    fn with_default(
        &mut self,
        pattern: &'a BindingPattern<'a>,
        fallback: &'a Expression<'a>,
        value: Expression<'o>,
    ) {
        let mut value = self.fallback(fallback, value);
        if D::IN_ORDER && pattern.is_object_pattern() {
            value = self.temporary(value);
        }
        self.pattern(pattern, value, true);
    }

    /// Upstream `build_fallback`: `value`, or `fallback` when it is `undefined`.
    fn fallback(&mut self, fallback: &'a Expression<'a>, value: Expression<'o>) -> Expression<'o> {
        let b = self.b;
        let parenthesized = self.hooks.parentheses(fallback) > 0;
        let hooks = &self.hooks;
        if is_simple_expression_in(fallback, &|e| hooks.parentheses(e) > 0) {
            return b.runtime("fallback", [value, self.hooks.rewrite(fallback)]);
        }
        // Upstream makes the thunk before it rewrites the fallback, so `() => f()` is `f`.
        let thunk = match fallback.get_inner_expression() {
            Expression::CallExpression(call)
                if !parenthesized
                    && call.arguments.is_empty()
                    && !call.optional
                    && matches!(call.callee, Expression::Identifier(_)) =>
            {
                self.hooks.rewrite(&call.callee)
            }
            fallback => b.arrow(b.parameters([]), self.hooks.rewrite(fallback)),
        };
        b.runtime("fallback", [value, thunk, b.boolean(true)])
    }

    fn object(
        &mut self,
        properties: &'a [BindingProperty<'a>],
        rest: Option<&'a BindingRestElement<'a>>,
        value: Expression<'o>,
        default: bool,
    ) {
        let b = self.b;
        let excluded: Vec<_> = if rest.is_some() {
            properties.iter().map(|p| self.excluded_key(p)).collect()
        } else {
            Vec::new()
        };
        for property in properties {
            // A member of an optional chain would join the chain.
            let object = match &value {
                Expression::ChainExpression(_) => b.parenthesized(value.clone_in(b.allocator())),
                value => value.clone_in(b.allocator()),
            };
            let member = match &property.key {
                PropertyKey::StaticIdentifier(key) => {
                    // Upstream reads the key as written.
                    if self.hooks.reads_props(&value, &key.name) {
                        b.member_at(b.id("$$props"), &key.name, key.span)
                    } else {
                        b.member_at(object, &key.name, key.span)
                    }
                }
                key => {
                    let key = match key.as_expression() {
                        Some(key) => self.hooks.rewrite(key),
                        None => b.key_expression(key.clone_in(b.allocator())),
                    };
                    b.computed(object, key)
                }
            };
            self.pattern(&property.value, member, default);
        }
        if let Some(rest) = rest {
            let value = b.runtime("exclude_from_object", [value, b.array(excluded)]);
            self.pattern(&rest.argument, value, default);
        }
    }

    /// A key `exclude_from_object` leaves out of the rest: its name as a string.
    fn excluded_key(&mut self, property: &'a BindingProperty<'a>) -> Expression<'o> {
        let b = self.b;
        if let Some(name) = literal_key_name(&property.key) {
            return b.string(&name);
        }
        let key = property.key.as_expression().expect("a computed key");
        b.call(b.id("String"), [self.hooks.rewrite(key)])
    }

    fn array(
        &mut self,
        elements: &'a [ArrayPatternElement<'a>],
        rest: Option<&'a BindingRestElement<'a>>,
        value: Expression<'o>,
        default: bool,
    ) {
        let b = self.b;
        #[expect(clippy::cast_precision_loss, reason = "a pattern has few elements")]
        let length = |n: usize| b.number(n as f64);
        let mut arguments = vec![value];
        if rest.is_none() {
            arguments.push(length(elements.len()));
        }
        let array = self.temporary(b.runtime("to_array", arguments));
        for (index, element) in elements.iter().enumerate() {
            if let Some(element) = element.as_binding_pattern() {
                let item = b.computed(array.clone_in(b.allocator()), length(index));
                self.pattern(element, item, default);
            }
        }
        if let Some(rest) = rest {
            let value = b.call(b.member(array, "slice"), [length(elements.len())]);
            self.pattern(&rest.argument, value, default);
        }
    }
}

/// The temporaries of `pattern` in the order it needs them, its default values' own aside.
fn temporaries(pattern: &BindingPattern<'_>, kinds: &mut Vec<Temporary>) {
    match pattern {
        BindingPattern::BindingIdentifier(_) => {}
        BindingPattern::ObjectPattern(object) => {
            for property in &object.properties {
                temporaries(&property.value, kinds);
            }
            if let Some(rest) = &object.rest {
                temporaries(&rest.argument, kinds);
            }
        }
        BindingPattern::ArrayPattern(array) => {
            kinds.push(Temporary::Array);
            for element in array
                .elements
                .iter()
                .filter_map(ArrayPatternElement::as_binding_pattern)
            {
                temporaries(element, kinds);
            }
            if let Some(rest) = &array.rest {
                temporaries(&rest.argument, kinds);
            }
        }
        BindingPattern::AssignmentPattern(assignment) => {
            temporaries_with_default(&assignment.left, kinds);
        }
    }
}

fn temporaries_with_default(pattern: &BindingPattern<'_>, kinds: &mut Vec<Temporary>) {
    if pattern.is_object_pattern() {
        kinds.push(Temporary::Object);
    }
    temporaries(pattern, kinds);
}

/// Each name `pattern` binds, and whether a default value applies to it.
pub(in crate::lower) fn bound_names<'a>(
    pattern: &'a BindingPattern<'a>,
    default: bool,
    f: &mut impl FnMut(&'a BindingIdentifier<'a>, bool),
) {
    match pattern {
        BindingPattern::BindingIdentifier(binding) => f(binding, default),
        BindingPattern::ObjectPattern(object) => {
            for property in &object.properties {
                bound_names(&property.value, default, f);
            }
            if let Some(rest) = &object.rest {
                bound_names(&rest.argument, default, f);
            }
        }
        BindingPattern::ArrayPattern(array) => {
            for element in array
                .elements
                .iter()
                .filter_map(ArrayPatternElement::as_binding_pattern)
            {
                bound_names(element, default, f);
            }
            if let Some(rest) = &array.rest {
                bound_names(&rest.argument, default, f);
            }
        }
        BindingPattern::AssignmentPattern(assignment) => bound_names(&assignment.left, true, f),
    }
}
