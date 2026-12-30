use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{
    BinaryOperator, Expression, LogicalOperator, Statement, UnaryOperator, VariableDeclarationKind,
};
use rsvelte_svelte_semantic::compiler_syntax_tree::{Attribute, AttributeValue, Element};
use rsvelte_svelte_semantic::evaluate::Evaluator;

use crate::lower::attributes::{is_directive, synthetic_value};
use crate::lower::bindings::needs_special_value;
use crate::lower::builder::Runtime;
use crate::lower::client::{ClientCompilationContext, Frag, Lists, NodeVar, normalize_attribute};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// The tail of upstream `RegularElement` for `<option>`, `<select>` and a bound checkbox or
    /// group: the value goes to the hidden `__value` once the children exist, then a `<select>`
    /// picks its option.
    pub(super) fn select_value(
        &self,
        el: &Element,
        tag: &str,
        attributes: &[Attribute],
        node: &NodeVar,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        let source_text = self.source_text;
        if self.has_custom_renderer() || !needs_special_value(source_text, tag, attributes) {
            return;
        }
        let value_attribute = attributes
            .iter()
            .find(|a| !is_directive(&a.value) && a.name.text(source_text) == "value");
        // The selection waits for an asynchronous mode.
        let async_multiple = tag == "select"
            && attributes.iter().any(|a| {
                !is_directive(&a.value)
                    && normalize_attribute(a.name.text(source_text)) == "multiple"
                    && self.is_async(a)
            });
        let synthetic = synthetic_value(
            self.compiler_syntax_tree,
            self.javascript,
            self.res,
            source_text,
            tag,
            el,
        );
        if let Some(e) = synthetic {
            let built = self.expression(e);
            let value = self.memoize(&mut frag.memo, e, built, false);
            let has_state = self.may_change(e);
            self.special_value(tag, node, (value, has_state), (false, true, false), l);
        } else if let Some(a) = value_attribute {
            let built = self.attribute_value(a, &mut frag.memo, false);
            let dynamic = !matches!(a.value, AttributeValue::Boolean | AttributeValue::Static(_));
            let selects = tag == "select" && dynamic;
            self.special_value(tag, node, built, (selects, false, async_multiple), l);
        }
        if tag != "select" {
            return;
        }
        let default_value = attributes.iter().find(|a| {
            !is_directive(&a.value)
                && normalize_attribute(a.name.text(source_text)) == "defaultValue"
        });
        if let Some(a) = default_value {
            let (value, has_state) = self.attribute_value(a, &mut frag.memo, false);
            let s = b.statement(b.runtime("set_default_select_value", [node.id(b), value]));
            if has_state {
                l.update.push(s);
            } else {
                self.initial_value(node, s, async_multiple, "__defaultValue", l);
            }
        }
        let dynamic_value = value_attribute.is_some_and(|a| {
            !matches!(a.value, AttributeValue::Boolean | AttributeValue::Static(_))
        });
        let bound = attributes.iter().any(|a| {
            matches!(a.value, AttributeValue::Bind(_)) && a.name.text(source_text) == "value"
        });
        if default_value.is_some() || dynamic_value || bound {
            l.initializer
                .push(b.statement(b.runtime("init_select", [node.id(b)])));
        }
    }

    /// Upstream `build_element_special_value_attribute`.
    fn special_value(
        &self,
        tag: &str,
        node: &NodeVar,
        (value, has_state): (Expression<'o>, bool),
        (select_with_value, synthetic, async_multiple): (bool, bool, bool),
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        let defined = Evaluator::in_scope(self.res, self.scope)
            .evaluate(&value)
            .is_defined;
        let build_update = |v: Expression<'o>| {
            let hidden = b.member(node.id(b), "__value");
            let second = select_with_value.then(|| v.clone_in(b.allocator()));
            let assignment = b.assign_member(hidden, v);
            let set_value = |assignment: Expression<'o>| {
                let rhs = if defined {
                    assignment
                } else {
                    b.logical(assignment, LogicalOperator::Coalesce, b.string(""))
                };
                b.assign_member(b.member(node.id(b), "value"), rhs)
            };
            let e = if let Some(v) = second {
                let select = b.runtime("select_option", [node.id(b), v]);
                b.sequence([set_value(assignment), select])
            } else if synthetic {
                assignment
            } else {
                set_value(assignment)
            };
            b.statement(e)
        };
        if has_state {
            let identifier = self.names.generate(&format!("{}_value", node.name()));
            let initializer = (tag == "option").then(|| b.object([]));
            l.initializer
                .push(b.declare(VariableDeclarationKind::Var, &identifier, initializer));
            let test = b.binary(
                b.id(&identifier),
                BinaryOperator::StrictInequality,
                b.assign_name(&identifier, value),
            );
            let update = build_update(b.id(&identifier));
            l.update.push(b.if_(test, b.block([update]), None));
        } else {
            self.initial_value(node, build_update(value), async_multiple, "__value", l);
        }
    }

    /// Sets a value that does not change, once the select's mode is ready: `property` tells
    /// whether it was set, as a later change of the mode does not set it again.
    fn initial_value(
        &self,
        node: &NodeVar,
        statement: Statement<'o>,
        async_multiple: bool,
        property: &str,
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        if async_multiple {
            let set = b.binary(b.string(property), BinaryOperator::In, node.id(b));
            let unset = b.unary(UnaryOperator::LogicalNot, set);
            l.update.push(b.if_(unset, b.block([statement]), None));
        } else {
            l.initializer.push(statement);
        }
    }
}
