use oxc_ast::ast::{BinaryOperator, Expression, LogicalOperator};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier, Part,
};
use rsvelte_svelte_syntax::syntax_tree::decode_attribute;
use rsvelte_typescript_tree::ExpressionIdentifier;

use super::ServerCompilationContext;
use super::promises::Promises;
use crate::lower::attributes::{is_boolean_attribute, is_directive};
use crate::lower::bindings::{BindStrategy, attribute_value, property_of};
use crate::lower::builder::Runtime;

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `build_element_attributes` (server): the attribute a binding renders, by name
    /// and value, or `None` when it renders nothing.
    fn bound_value(
        &self,
        element: CompilerNodeIdentifier,
        tag: &str,
        attributes: &[Attribute],
        a: &Attribute,
        promises: &mut Promises<'o>,
    ) -> Option<(String, Expression<'o>)> {
        let AttributeValue::Bind(e) = a.value else {
            unreachable!("called on bindings")
        };
        let name = a.name.text(self.source_text);
        let file = || {
            matches!(
                attribute_value(self.source_text, attributes, "type"),
                Some(AttributeValue::Static(t)) if &**t == "file"
            )
        };
        let skipped = match name {
            "value" => matches!(tag, "select" | "textarea") || file(),
            // Upstream renders any name its table lacks, such as an inherited `toString`.
            _ => property_of(name)
                .is_some_and(|p| p.client_only || p.strategy == BindStrategy::ContentEditable),
        };
        if skipped {
            return None;
        }
        if name == "group" {
            return self
                .group_checked(attributes, e, promises)
                .map(|c| ("checked".to_owned(), c));
        }
        Some((
            self.attribute_name(element, name).into_owned(),
            self.promised_bound(e, promises),
        ))
    }

    /// A group checks the input whose `value` it holds: one of a checkbox group's values, or a
    /// radio group's value.
    fn group_checked(
        &self,
        attributes: &[Attribute],
        e: ExpressionIdentifier,
        promises: &mut Promises<'o>,
    ) -> Option<Expression<'o>> {
        let b = self.b;
        let target = self.promised(e, promises);
        let value = attributes
            .iter()
            .find(|a| !is_directive(&a.value) && a.name.text(self.source_text) == "value")?;
        let value = self.attribute_value(value, false, false, promises);
        let checkbox = matches!(
            attribute_value(self.source_text, attributes, "type"),
            Some(AttributeValue::Static(t)) if &**t == "checkbox"
        );
        Some(if checkbox {
            let chosen = b.logical(target, LogicalOperator::Coalesce, b.array([]));
            b.call(b.member(chosen, "includes"), [value])
        } else {
            b.binary(target, BinaryOperator::StrictEquality, value)
        })
    }

    /// Upstream's `content`: the body a content binding renders in place of the children; the
    /// last one wins.
    pub(super) fn element_body(
        &self,
        tag: &str,
        attributes: &[Attribute],
        promises: &mut Promises<'o>,
    ) -> Option<Expression<'o>> {
        let b = self.b;
        let mut body = None;
        for a in attributes {
            let name = a.name.text(self.source_text);
            let AttributeValue::Bind(e) = a.value else {
                if tag == "textarea" && name == "value" && !is_directive(&a.value) {
                    let value = match &a.value {
                        // Upstream doubles a leading newline, which the parser drops.
                        AttributeValue::Static(v) if starts_with_newline(v) => {
                            b.string(&format!("\n{v}"))
                        }
                        AttributeValue::Interpolated(parts)
                            if let Some(Part::Text(t)) = parts.first()
                                && starts_with_newline(&decode_attribute(
                                    t.text(self.source_text),
                                )) =>
                        {
                            self.interpolated_after("\n", parts, false, promises)
                        }
                        _ => self.attribute_value(a, false, false, promises),
                    };
                    body = Some(b.runtime("escape", [value]));
                }
                continue;
            };
            if tag == "textarea" && name == "value" {
                body = Some(b.runtime("escape", [self.promised_bound(e, promises)]));
            } else if property_of(name).is_some_and(|p| p.strategy == BindStrategy::ContentEditable)
            {
                let value = self.promised_bound(e, promises);
                // `innerHTML` is the one binding upstream does not escape.
                body = Some(if name == "innerHTML" {
                    value
                } else {
                    b.runtime("escape", [value])
                });
            }
        }
        body
    }

    /// The value of a binding to `e`: a getter's call for a getter and a setter.
    pub(super) fn bound(&self, e: ExpressionIdentifier) -> Expression<'o> {
        match self.javascript.get_expression(e).get_inner_expression() {
            Expression::SequenceExpression(s) if let [get, _] = s.expressions.as_slice() => {
                self.b.call(self.rewrite().expression(get), [])
            }
            _ => self.expression(e),
        }
    }

    fn promised_bound(
        &self,
        e: ExpressionIdentifier,
        promises: &mut Promises<'o>,
    ) -> Expression<'o> {
        self.promise(self.bound(e), &self.suspension(e), promises)
    }

    /// The attribute each binding of `attributes` renders, as [`Self::bound_value`].
    pub(super) fn bound_values(
        &self,
        element: CompilerNodeIdentifier,
        tag: &str,
        attributes: &[Attribute],
        promises: &mut Promises<'o>,
    ) -> Vec<Option<(String, Expression<'o>)>> {
        (attributes.iter())
            .filter(|a| matches!(a.value, AttributeValue::Bind(_)))
            .map(|a| self.bound_value(element, tag, attributes, a, promises))
            .collect()
    }

    /// Upstream `BindDirective` (server): the bound value as an attribute.
    pub(super) fn bound_attribute(&self, name: &str, value: Expression<'o>) -> Expression<'o> {
        let b = self.b;
        let mut arguments = vec![b.string(name), value];
        if is_boolean_attribute(name) {
            arguments.push(b.boolean(true));
        }
        b.runtime("attr", arguments)
    }
}

/// Upstream's `regex_starts_with_newline`.
fn starts_with_newline(text: &str) -> bool {
    text.starts_with('\n') || text.starts_with("\r\n")
}
