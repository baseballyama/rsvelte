use oxc_ast::ast::{Expression, PropertyKey};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier,
};

use crate::lower::attributes::{event_attribute, implicit_attributes, is_behaviour};
use crate::lower::builder::Runtime;
use crate::lower::client::memo::Effect;
use crate::lower::client::{ClientCompilationContext, Lists, Memo, NodeVar, normalize_attribute};
use crate::lower::script::Exempt;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `build_attribute_effect`: every attribute and spread, in order, as one object the
    /// runtime diffs, with its own memoized values.
    pub(in crate::lower::client) fn attribute_effect(
        &self,
        identifier: CompilerNodeIdentifier,
        tag: &str,
        attributes: &[Attribute],
        node: &NodeVar,
        remove_defaults: bool,
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        let mut memo = Memo::default();
        let mut values = Vec::with_capacity(attributes.len());
        let mut class_directives = Vec::new();
        let mut style_directives = Vec::new();
        // A `<svelte:element>` has no template to hold its `is`.
        let is = (tag != "svelte:element")
            .then(|| self.template_is(identifier, attributes))
            .flatten()
            .map(|(a, _)| a);
        for a in attributes {
            if is.is_some_and(|is| std::ptr::eq(is, a)) {
                continue;
            }
            match a.value {
                _ if is_behaviour(&a.value) => continue,
                AttributeValue::Bind(_) => continue,
                AttributeValue::Class(_) => {
                    class_directives.push(a);
                    continue;
                }
                AttributeValue::Style { .. } => {
                    style_directives.push(a);
                    continue;
                }
                AttributeValue::Spread(e) => {
                    let built = self.expression(e);
                    let v = self.memoize(&mut memo, e, built, false);
                    values.push(b.spread_property(v));
                    continue;
                }
                _ => {}
            }
            let event = event_attribute(self.source_text, a).is_some();
            let exempt = if event { Exempt::HANDLER } else { Exempt::NONE };
            let (value, _) = self.value_of(a, &mut memo, false, exempt);
            let raw_name = a.name.text(self.source_text);
            if event
                && matches!(
                    value,
                    Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
                )
            {
                // A stable handler, so the runtime does not remove and re-add it on every update.
                let handler = self.names.generate("event_handler");
                l.initializer.push(b.var(&handler, value));
                values.push(b.init(raw_name, b.id(&handler)));
            } else {
                let name = if tag == "select"
                    && !self.has_custom_renderer()
                    && normalize_attribute(raw_name) == "defaultValue"
                {
                    "defaultValue"
                } else {
                    raw_name
                };
                values.push(b.init(name, value));
            }
        }
        let implicit =
            implicit_attributes(self.source_text, attributes, self.an.scoped[identifier]);
        for (name, empty) in [("class", implicit.class), ("style", implicit.style)] {
            if empty {
                values.push(b.init(name, b.string("")));
            }
        }
        if !class_directives.is_empty() {
            let (object, _) = self.class_directives(&class_directives, &mut memo);
            let key = PropertyKey::from(b.member(b.id("$"), "CLASS"));
            values.push(b.property(key, object));
        }
        if !style_directives.is_empty() {
            let (object, _) = self.style_directives(&style_directives, &mut memo);
            let key = PropertyKey::from(b.member(b.id("$"), "STYLE"));
            values.push(b.property(key, object));
        }
        let mut object = b.object(values);
        let Effect {
            parameters,
            values: [sync, awaited, blockers],
        } = memo.into_effect_of(self, &mut object);
        let arrow = b.arrow(parameters, object);
        let hash = self.an.scoped[identifier]
            .then_some(self.identity.stylesheet_hash.as_deref())
            .flatten()
            .map(|h| b.string(h));
        let remove = remove_defaults.then(|| b.boolean(true));
        let call = b.runtime_some(
            "attribute_effect",
            vec![
                Some(node.id(b)),
                Some(arrow),
                sync,
                awaited,
                blockers,
                hash,
                remove,
                self.hydration_unchecked(identifier)
                    .then(|| b.boolean(true)),
            ],
        );
        l.initializer.push(b.statement(call));
    }
}
