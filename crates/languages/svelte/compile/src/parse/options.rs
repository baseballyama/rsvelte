//! `<svelte:options>`, as svelte's `read_options` reads it.

use std::borrow::Cow;

use oxc_ast::ast::{Expression, Function, ObjectExpression, ObjectPropertyKind, PropertyKey};
use rsvelte_svelte_syntax::syntax_tree::{
    Attribute, AttributeKind, AttributeValue, Part, TemplateNode, decode_attribute,
};

use super::Printer;
use crate::render_plan::Namespace;

impl<'a> Printer<'a> {
    pub(super) fn options(&mut self) {
        let component = self.component;
        let Some(&node) = component
            .children(component.root)
            .iter()
            .find(|&&node| self.is_options(node))
        else {
            self.out.null();
            return;
        };
        let TemplateNode::Element {
            attributes, span, ..
        } = component.node(node)
        else {
            unreachable!("svelte:options is an element");
        };
        self.out.object();
        self.span(*span);
        self.out.key("attributes");
        self.attributes(*attributes, "svelte:options");
        for attribute in component.attributes(*attributes) {
            if attribute.kind != AttributeKind::Attribute {
                continue;
            }
            let name = self.text(attribute.name);
            match name {
                "runes" | "immutable" | "accessors" | "preserveWhitespace" => {
                    let value = component
                        .svelte_option_flag(self.source, name)
                        .unwrap_or(true);
                    self.out.dynamic_key(name).boolean(value);
                }
                "namespace" => {
                    if let Some(text) = self.static_value(attribute) {
                        let namespace = Namespace::parse(&text);
                        self.out.key("namespace").string(namespace.name());
                    }
                }
                "css" => {
                    if let Some(text) = self.static_value(attribute) {
                        self.out.key("css").string(&text);
                    }
                }
                "customRenderer" => self.custom_renderer(attribute),
                "customElement" => self.custom_element(attribute),
                _ => {}
            }
        }
        self.out.end();
    }

    /// The string of an attribute whose value is one text or one string literal.
    fn static_value(&self, attribute: &Attribute) -> Option<Cow<'a, str>> {
        let AttributeValue::Parts(parts) = attribute.value else {
            return None;
        };
        match self.component.parts(parts) {
            [Part::Text(span)] => Some(decode_attribute(self.text(*span))),
            [Part::Expression { expression, .. }] => {
                string(self.component.javascript.get_expression(*expression)).map(Cow::Borrowed)
            }
            [] => Some(Cow::Borrowed("")),
            _ => None,
        }
    }

    fn custom_renderer(&mut self, attribute: &Attribute) {
        if let Some(text) = self.static_value(attribute) {
            self.out.key("customRenderer").string(&text);
        } else if let Some(expression) = self.value_expression(attribute)
            && matches!(
                self.component.javascript.get_expression(expression),
                Expression::NullLiteral(_)
            )
        {
            self.out.key("customRenderer").null();
        }
    }

    fn custom_element(&mut self, attribute: &Attribute) {
        if let Some(tag) = self.static_value(attribute) {
            self.out.key("customElement").object();
            self.out.key("tag").string(&tag);
            self.out.end();
            return;
        }
        let Some(expression) = self.value_expression(attribute) else {
            return;
        };
        let Expression::ObjectExpression(object) =
            self.component.javascript.get_expression(expression)
        else {
            return;
        };
        self.out.key("customElement").object();
        if let Some(tag) = property(object, "tag").and_then(Value::expression) {
            if let Some(text) = string(tag) {
                self.out.key("tag").string(text);
            } else if matches!(tag, Expression::NullLiteral(_)) {
                self.out.key("tag").null();
            }
        }
        if let Some(Expression::ObjectExpression(props)) =
            property(object, "props").and_then(Value::expression)
        {
            self.out.key("props").object();
            for (name, value) in properties(props) {
                let Some(Expression::ObjectExpression(prop)) = value.expression() else {
                    continue;
                };
                self.out.dynamic_key(name).object();
                for (key, value) in properties(prop) {
                    let Some(value) = value.expression() else {
                        continue;
                    };
                    match key {
                        "type" | "attribute" => {
                            if let Some(text) = string(value) {
                                self.out.dynamic_key(key).string(text);
                            }
                        }
                        "reflect" => {
                            if let Expression::BooleanLiteral(literal) = value {
                                self.out.dynamic_key(key).boolean(literal.value);
                            }
                        }
                        _ => {}
                    }
                }
                self.out.end();
            }
            self.out.end();
        }
        if let Some(shadow) = property(object, "shadow").and_then(Value::expression) {
            if let Some(text) = string(shadow) {
                self.out.key("shadow").string(text);
            } else if matches!(shadow, Expression::ObjectExpression(_)) {
                self.out.key("shadow");
                self.javascript(shadow);
            }
        }
        match property(object, "extend") {
            Some(Value::Expression(extend)) => {
                self.out.key("extend");
                self.javascript(extend);
            }
            Some(Value::Method(extend)) => {
                self.out.key("extend");
                self.javascript(extend);
            }
            None => {}
        }
        self.out.end();
    }
}

/// A property's value, where a method's value is its function, as in `ESTree`.
#[derive(Clone, Copy)]
enum Value<'o, 'a> {
    Expression(&'o Expression<'a>),
    Method(&'o Function<'a>),
}

impl<'o, 'a> Value<'o, 'a> {
    const fn expression(self) -> Option<&'o Expression<'a>> {
        match self {
            Self::Expression(expression) => Some(expression),
            Self::Method(_) => None,
        }
    }
}

/// The properties of an object literal with a plain name, as `name: value`.
fn properties<'o, 'a>(
    object: &'o ObjectExpression<'a>,
) -> impl Iterator<Item = (&'o str, Value<'o, 'a>)> {
    object.properties.iter().filter_map(|property| {
        let (key, value) = match property {
            ObjectPropertyKind::ObjectProperty(property) => {
                (&property.key, Value::Expression(&property.value))
            }
            ObjectPropertyKind::MethodProperty(method) => {
                (&method.key, Value::Method(&method.value))
            }
            ObjectPropertyKind::SpreadProperty(_) => return None,
        };
        match key {
            PropertyKey::StaticIdentifier(name) => Some((name.name.as_str(), value)),
            _ => None,
        }
    })
}

/// The value of a string literal.
fn string<'o>(expression: &'o Expression<'_>) -> Option<&'o str> {
    match expression {
        Expression::StringLiteral(literal) => literal.value.as_str(),
        _ => None,
    }
}

/// The value of the first property named `name`, as svelte finds it.
fn property<'o, 'a>(object: &'o ObjectExpression<'a>, name: &str) -> Option<Value<'o, 'a>> {
    properties(object)
        .find(|&(key, _)| key == name)
        .map(|(_, value)| value)
}
