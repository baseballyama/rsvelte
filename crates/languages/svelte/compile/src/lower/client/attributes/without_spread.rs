use std::borrow::Cow;

use oxc_ast::ast::{Expression, Statement};
use rsvelte_svelte_semantic::analyze::cannot_be_set_statically;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier, NodeKind, Part,
};

use crate::input::Target;
use crate::lower::attributes::{
    can_use_literal, event_attribute, implicit_attributes, is_behaviour, is_directive,
    is_dom_property, scoped_class,
};
use crate::lower::bindings::needs_special_value;
use crate::lower::builder::Runtime;
use crate::lower::client::memo::effect_arguments;
use crate::lower::client::{
    ClientCompilationContext, Frag, Lists, Memo, NodeVar, R, normalize_attribute,
};
use crate::lower::unsupported;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// The attribute loop of upstream `RegularElement` (no spread).
    pub(in crate::lower::client) fn element_attributes(
        &mut self,
        identifier: CompilerNodeIdentifier,
        tag: &str,
        attributes: &[Attribute],
        node: &NodeVar,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) -> R<()> {
        let class_directives: Vec<&Attribute> = (attributes.iter())
            .filter(|a| matches!(a.value, AttributeValue::Class(_)))
            .collect();
        let style_directives: Vec<&Attribute> = (attributes.iter())
            .filter(|a| matches!(a.value, AttributeValue::Style { .. }))
            .collect();
        let in_markup = !self.has_custom_renderer()
            && self.plan.named(identifier) == crate::render_plan::Namespace::Html;
        let defaults = self.defaults(identifier, tag, attributes);
        let unchecked = self.hydration_unchecked(identifier);
        let custom_element = !self.has_custom_renderer() && self.is_custom_element(identifier);
        let is = self.template_is(identifier, attributes).map(|(a, _)| a);
        for a in attributes
            .iter()
            .filter(|&a| !is.is_some_and(|is| std::ptr::eq(is, a)))
        {
            if is_behaviour(&a.value)
                || matches!(
                    a.value,
                    AttributeValue::Bind(_)
                        | AttributeValue::Class(_)
                        | AttributeValue::Style { .. }
                )
            {
                continue;
            }
            let raw_name = a.name.text(self.source_text);
            if let Some(handler) = event_attribute(self.source_text, a) {
                self.event(raw_name, handler, node, l);
                continue;
            }
            // Upstream `get_attribute_name`: svg and MathML keep the name's case.
            let attribute_name = if in_markup {
                normalize_attribute(raw_name)
            } else {
                Cow::Borrowed(raw_name)
            };
            // `select_value` sets these once the options exist.
            if !self.has_custom_renderer()
                && ((raw_name == "value" && needs_special_value(self.source_text, tag, attributes))
                    || (tag == "select" && attribute_name == "defaultValue"))
            {
                continue;
            }
            let literal = match &a.value {
                AttributeValue::Boolean => Some(None),
                AttributeValue::Static(v) => Some(Some(v.to_string())),
                _ => None,
            };
            if !custom_element
                && !cannot_be_set_statically(raw_name)
                && (attribute_name != "value" || tag != "textarea")
                && can_use_literal(&attribute_name, &class_directives, &style_directives)
                && let Some(value) = literal
            {
                self.static_attribute(frag, identifier, raw_name, &attribute_name, value);
            } else if attribute_name == "class" {
                self.set_class(
                    identifier,
                    node,
                    Some(a),
                    &class_directives,
                    &mut frag.memo,
                    l,
                );
            } else if attribute_name == "autofocus" && !self.has_custom_renderer() {
                l.initializer.push(self.autofocus(node, a)?);
            } else if attribute_name == "style" {
                self.set_style(node, Some(a), &style_directives, &mut frag.memo, l);
            } else if in_markup && tag == "select" && attribute_name == "multiple" {
                self.multiple(node, a, frag, l);
            } else if custom_element {
                l.initializer
                    .push(self.custom_element_data(node, raw_name, a));
            } else {
                let (value, has_state) = self.attribute_value(a, &mut frag.memo, false);
                let s = self.b.statement(self.attribute_update(
                    node,
                    &attribute_name,
                    value,
                    defaults,
                    unchecked,
                ));
                if has_state {
                    l.update.push(s);
                } else {
                    l.initializer.push(s);
                }
            }
        }
        let implicit =
            implicit_attributes(self.source_text, attributes, self.an.scoped[identifier]);
        // A custom element takes no attribute from the template, so it sets its scoping class too.
        if implicit.class && (!class_directives.is_empty() || custom_element) {
            self.set_class(identifier, node, None, &class_directives, &mut frag.memo, l);
        } else if implicit.class {
            self.static_attribute(frag, identifier, "class", "class", Some(String::new()));
        }
        if implicit.style {
            self.set_style(node, None, &style_directives, &mut frag.memo, l);
        }
        Ok(())
    }

    fn is_custom_element(&self, identifier: CompilerNodeIdentifier) -> bool {
        let tree = self.compiler_syntax_tree;
        matches!(&tree.node(identifier).kind,
            NodeKind::Element(el) if tree.is_custom_element(el, self.source_text))
    }

    /// Upstream puts an `is` whose value builds to a string literal in the template, where the
    /// parser needs it, and nowhere else.
    pub(in crate::lower::client) fn template_is<'a>(
        &self,
        identifier: CompilerNodeIdentifier,
        attributes: &'a [Attribute],
    ) -> Option<(&'a Attribute, String)> {
        if self.plan.namespace(identifier) != crate::render_plan::Namespace::Html {
            return None;
        }
        attributes.iter().find_map(|a| {
            if a.name.text(self.source_text) != "is" {
                return None;
            }
            let value = match &a.value {
                AttributeValue::Static(v) => return Some((a, v.to_string())),
                &AttributeValue::Expression { expression, .. } => self.expression(expression),
                AttributeValue::Interpolated(parts) => {
                    self.chunk(&self.chunk_items(parts), None, false).0
                }
                _ => return None,
            };
            match value {
                Expression::StringLiteral(literal) => Some((
                    a,
                    crate::lower::javascript::string_value(literal.value).into_owned(),
                )),
                _ => None,
            }
        })
    }

    /// Upstream reads an `autofocus` value once, unmemoized, when the element is created.
    fn autofocus(&self, node: &NodeVar, a: &Attribute) -> R<Statement<'o>> {
        let b = self.b;
        let value = match &a.value {
            AttributeValue::Boolean => b.boolean(true),
            AttributeValue::Static(v) => b.string(v),
            &(AttributeValue::Expression { expression, .. }
            | AttributeValue::Shorthand(expression)) => self.expression(expression),
            _ => return unsupported("an interpolated `autofocus` attribute", a.span),
        };
        Ok(b.statement(b.runtime("autofocus", [node.id(b), value])))
    }

    /// Upstream sets a custom element's attribute as data, each in its own effect, since a
    /// setter need not be idempotent; the name keeps its case.
    fn custom_element_data(&self, node: &NodeVar, name: &str, a: &Attribute) -> Statement<'o> {
        let b = self.b;
        let mut memo = Memo::default();
        let (value, has_state) = self.attribute_value(a, &mut memo, false);
        let call = b.runtime(
            "set_custom_element_data",
            [node.id(b), b.string(name), value],
        );
        self.isolated_update(memo, call, has_state)
    }

    /// The template holds `multiple`, so that the browser neither selects the first option by
    /// itself nor drops all selected ones but the last; the mode itself is set before the value.
    fn multiple(&self, node: &NodeVar, a: &Attribute, frag: &mut Frag<'o>, l: &mut Lists<'o>) {
        let b = self.b;
        frag.tpl.set_prop("multiple", Some(String::new()));
        if self.is_async(a) {
            // The mode and the selection share an effect, so that they wait for the same.
            let (value, _) = self.attribute_value(a, &mut frag.memo, false);
            let call = b.runtime("set_multiple", [node.id(b), value]);
            l.update.push(b.statement(call));
            return;
        }
        let mut memo = Memo::default();
        let (value, has_state) = self.attribute_value(a, &mut memo, false);
        if matches!(&value, Expression::BooleanLiteral(literal) if literal.value) {
            return;
        }
        let call = b.runtime("set_multiple", [node.id(b), value]);
        l.initializer
            .push(self.isolated_update(memo, call, has_state));
    }

    /// Whether the attribute's value waits for something.
    pub(in crate::lower::client) fn is_async(&self, a: &Attribute) -> bool {
        match &a.value {
            &(AttributeValue::Expression { expression, .. }
            | AttributeValue::Shorthand(expression)) => self.suspension(expression).is_async(),
            AttributeValue::Interpolated(parts) => parts.iter().any(|part| {
                matches!(*part, Part::Expression { expression, .. }
                    if self.suspension(expression).is_async())
            }),
            _ => false,
        }
    }

    /// An update in an effect of its own.
    fn isolated_update(
        &self,
        memo: Memo<'o>,
        mut call: Expression<'o>,
        has_state: bool,
    ) -> Statement<'o> {
        let b = self.b;
        if !has_state {
            return b.statement(call);
        }
        let effect = memo.into_effect_of(self, &mut call);
        let callback = b.arrow(effect.parameters, call);
        let arguments = effect_arguments(callback, effect.values);
        b.statement(b.runtime_some("template_effect", arguments))
    }

    fn static_attribute(
        &self,
        frag: &mut Frag<'o>,
        identifier: CompilerNodeIdentifier,
        raw_name: &str,
        attribute_name: &str,
        value: Option<String>,
    ) {
        let mut value = value;
        if attribute_name == "class"
            && self.an.scoped[identifier]
            && let Some(hash) = &self.identity.stylesheet_hash
        {
            value = Some(scoped_class(
                value.as_deref().unwrap_or(""),
                hash,
                Target::Client,
            ));
        }
        if attribute_name != "class"
            || value.as_deref().is_some_and(|v| !v.is_empty())
            || value.is_none()
        {
            frag.tpl.set_prop(raw_name, Some(value.unwrap_or_default()));
        }
    }

    /// Upstream `is_ignored(element, 'hydration_attribute_changed')`: the runtime then keeps an
    /// attribute the server rendered differently.
    pub(in crate::lower::client) fn hydration_unchecked(
        &self,
        identifier: CompilerNodeIdentifier,
    ) -> bool {
        let span = self.compiler_syntax_tree.node(identifier).span;
        self.tracker.ignored(span, "hydration_attribute_changed")
    }

    /// Upstream sets a default through the runtime beside the value it would override.
    fn defaults(
        &self,
        identifier: CompilerNodeIdentifier,
        tag: &str,
        attributes: &[Attribute],
    ) -> Defaults {
        let source_text = self.source_text;
        let tree = self.compiler_syntax_tree;
        let attribute = |name| {
            attributes
                .iter()
                .find(|a| !is_directive(&a.value) && a.name.text(source_text) == name)
        };
        let content = || {
            let NodeKind::Element(el) = &tree.node(identifier).kind else {
                unreachable!("an element")
            };
            !tree.children(el.children).is_empty()
        };
        Defaults {
            value: attribute("value").is_some_and(|a| matches!(a.value, AttributeValue::Static(_)))
                || (tag == "textarea" && content()),
            checked: attribute("checked")
                .is_some_and(|a| matches!(a.value, AttributeValue::Boolean)),
        }
    }

    /// Upstream `build_element_attribute_update`.
    fn attribute_update(
        &self,
        node: &NodeVar,
        name: &str,
        value: Expression<'o>,
        defaults: Defaults,
        unchecked: bool,
    ) -> Expression<'o> {
        let b = self.b;
        let x = node.id(b);
        match name {
            "defaultValue" if defaults.value => b.runtime("set_default_value", [x, value]),
            "defaultChecked" if defaults.checked => b.runtime("set_default_checked", [x, value]),
            "muted" if !self.has_custom_renderer() => b.assign_member(b.member(x, "muted"), value),
            "value" => b.runtime("set_value", [x, value]),
            "checked" => b.runtime("set_checked", [x, value]),
            "selected" => b.runtime("set_selected", [x, value]),
            _ if is_dom_property(name) && !self.has_custom_renderer() => {
                b.assign_member(b.member(x, name), value)
            }
            _ => {
                let method = if name.starts_with("xlink") && !self.has_custom_renderer() {
                    "set_xlink_attribute"
                } else {
                    "set_attribute"
                };
                let unchecked = unchecked.then(|| b.boolean(true));
                b.runtime_some(
                    method,
                    vec![Some(x), Some(b.string(name)), Some(value), unchecked],
                )
            }
        }
    }
}

/// Which default upstream sets through the runtime: beside a text `value` (or a `<textarea>`'s
/// content), and beside a bare `checked`.
#[derive(Clone, Copy)]
struct Defaults {
    value: bool,
    checked: bool,
}
