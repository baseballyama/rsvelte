use std::borrow::Cow;

use oxc_ast::ast::{Expression, ObjectPropertyKind};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier, NodeKind,
};

use super::escaped_text;
use crate::lower::attributes::{event_attribute, implicit_attributes, is_behaviour};
use crate::lower::builder::Runtime;
use crate::lower::server::ServerCompilationContext;
use crate::lower::server::events::{capture_event, capture_load_events, push_captured_events};
use crate::lower::server::promises::Promises;
use crate::lower::server::template::Template;

const ELEMENT_IS_INPUT: u32 = 1 << 2;

const ELEMENT_IS_NAMESPACED: u32 = 1;
const ELEMENT_PRESERVE_ATTRIBUTE_CASE: u32 = 1 << 1;

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `build_element_attributes`' spread path: `build_element_spread_attributes` and
    /// `prepare_element_spread`.
    pub(super) fn spread_attributes(
        &self,
        identifier: CompilerNodeIdentifier,
        tag: &str,
        list: &'o [Attribute],
        promises: &mut Promises<'o>,
        template: &mut Template<'_, 'o>,
    ) {
        let (arguments, events) = self.spread_args(identifier, tag, list, false, promises);
        let call = self.b.runtime_some("attributes", arguments);
        template.expression(call);
        push_captured_events(template, &events);
    }

    /// Upstream `prepare_element_spread`'s arguments. `all` is `prepare_element_spread_object`,
    /// which keeps every attribute; otherwise the spread path of `build_element_attributes`
    /// filters events (returned for capture) and the values the runtime sets elsewhere.
    pub(in crate::lower::server) fn spread_args(
        &self,
        identifier: CompilerNodeIdentifier,
        tag: &str,
        list: &'o [Attribute],
        all: bool,
        promises: &mut Promises<'o>,
    ) -> (Vec<Option<Expression<'o>>>, Vec<&'o str>) {
        let b = self.b;
        let mut events = Vec::new();
        let mut props: Vec<ObjectPropertyKind<'o>> = Vec::with_capacity(list.len());
        // Upstream reads the bindings' values first, then the directives', then the others'.
        let mut bound =
            (self.bound_values(identifier, tag, if all { &[] } else { list }, promises))
                .into_iter();
        let class_directives: Vec<_> = (list.iter())
            .filter_map(|a| match a.value {
                AttributeValue::Class(e) => Some((a.name.text(self.source_text), e)),
                _ => None,
            })
            .collect();
        let style_directives: Vec<_> = (list.iter())
            .filter(|a| matches!(a.value, AttributeValue::Style { .. }))
            .collect();
        let classes = (!class_directives.is_empty()).then(|| {
            b.object(
                (class_directives.iter())
                    .map(|&(name, e)| b.init(name, self.promised(e, promises))),
            )
        });
        let styles = self.spread_styles(&style_directives, promises);
        for a in list {
            let raw_name = a.name.text(self.source_text);
            match a.value {
                AttributeValue::Bind(e) => {
                    // `prepare_element_spread_object` keeps every binding.
                    let value = if all {
                        Some((
                            self.attribute_name(identifier, raw_name).into_owned(),
                            self.bound(e),
                        ))
                    } else {
                        bound.next().flatten()
                    };
                    if let Some((name, value)) = value {
                        props.push(b.init(&name, value));
                    }
                    continue;
                }
                AttributeValue::Use { .. } => {
                    capture_load_events(&mut events, tag);
                    continue;
                }
                _ if is_behaviour(&a.value) => continue,
                AttributeValue::Class(_) | AttributeValue::Style { .. } => continue,
                AttributeValue::Spread(e) => {
                    let v = self.promised(e, promises);
                    props.push(b.spread_property(v));
                    capture_load_events(&mut events, tag);
                    continue;
                }
                _ if all => {}
                _ if raw_name == "value" && matches!(tag, "select" | "textarea") => continue,
                _ if event_attribute(self.source_text, a).is_some() => {
                    capture_event(&mut events, tag, raw_name);
                    continue;
                }
                _ if tag != "input" && matches!(raw_name, "defaultValue" | "defaultChecked") => {
                    continue;
                }
                _ => {}
            }
            let mut name = self.attribute_name(identifier, raw_name);
            if tag == "select" && name == "defaultvalue" {
                name = Cow::Borrowed("defaultValue");
            }
            let trim = matches!(&*name, "class" | "style");
            let value = match &a.value {
                AttributeValue::Static(v) => b.string(&escaped_text(v, trim)),
                // `prepare_element_spread_object` writes a class as it is, without `clsx`.
                _ => self.attribute_value(a, trim, raw_name == "class" && !all, promises),
            };
            props.push(b.init(&name, value));
        }
        let implicit = implicit_attributes(self.source_text, list, self.an.scoped[identifier]);
        for (name, empty) in [("class", implicit.class), ("style", implicit.style)] {
            if empty {
                props.push(b.init(name, b.string("")));
            }
        }
        let object = b.object(props);
        let hash = if self.an.scoped[identifier] {
            self.identity.stylesheet_hash.as_deref()
        } else {
            None
        };
        let hash = hash.map(|h| b.string(h));
        let flags = self.spread_flags(identifier, tag);
        let flags = (flags != 0).then(|| b.number(f64::from(flags)));
        (vec![Some(object), hash, classes, styles, flags], events)
    }
}

impl ServerCompilationContext<'_, '_> {
    /// Upstream `prepare_element_spread`'s flags.
    fn spread_flags(&self, identifier: CompilerNodeIdentifier, tag: &str) -> u32 {
        let tree = self.compiler_syntax_tree;
        let custom = matches!(&tree.node(identifier).kind,
            NodeKind::Element(el) if tree.is_custom_element(el, self.source_text));
        if self.plan.named(identifier) != crate::render_plan::Namespace::Html {
            ELEMENT_IS_NAMESPACED | ELEMENT_PRESERVE_ATTRIBUTE_CASE
        } else if custom {
            ELEMENT_PRESERVE_ATTRIBUTE_CASE
        } else if tag == "input" {
            ELEMENT_IS_INPUT
        } else {
            0
        }
    }
}
