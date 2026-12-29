use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::compiler_syntax_tree::{Attribute, AttributeValue, MetadataTag};

use super::{ClientCompilationContext, Lists, NodeVar};
use crate::lower::builder::Runtime;
use crate::lower::global_binding_table::GlobalBinding;
use crate::lower::script::{Bound, Exempt, Held};

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn global_binding(
        &self,
        attribute: &Attribute,
        attributes: &[Attribute],
        tag: MetadataTag,
        lists: &mut Lists<'o>,
    ) {
        let b = self.b;
        let AttributeValue::Bind(expression) = attribute.value else {
            unreachable!("a binding")
        };
        let suspension = self.suspension(expression);
        let after = |call| self.after_blockers(&suspension, b.statement(call));
        let name = attribute.name.text(self.source_text);
        let binding = GlobalBinding::of(tag, name).expect("global bindings are validated");
        if !matches!(binding, GlobalBinding::This) {
            lists.initializer.extend(self.validate_binding(attribute));
        }
        if matches!(binding, GlobalBinding::Element) {
            let call = self.binding(
                attribute,
                attributes,
                "svelte:body",
                &NodeVar::bare("$.document.body"),
            );
            lists.after.push(after(call));
            return;
        }
        let global = || {
            b.member(
                b.id("$"),
                if tag == MetadataTag::Window {
                    "window"
                } else {
                    "document"
                },
            )
        };
        if matches!(binding, GlobalBinding::This) {
            let target = if tag == MetadataTag::Body {
                b.member(global(), "body")
            } else {
                global()
            };
            let call = self.bind_this(expression, target, false, Exempt::BINDING, Bound::Built);
            lists.initializer.push(after(call));
            return;
        }
        let (get, set) = if matches!(binding, GlobalBinding::Scroll(_)) {
            let (get, set) = self.binding_accessors(expression, Held::Proxied);
            (Some(get), set)
        } else {
            (None, self.binding_setter(expression, Held::Proxied))
        };
        let call = match binding {
            GlobalBinding::This => unreachable!("bound above"),
            GlobalBinding::Size => b.runtime("bind_window_size", [b.string(name), set]),
            GlobalBinding::Scroll(axis) => {
                let get = get.expect("a scroll getter");
                let same = matches!((&get, &set),
                    (Expression::Identifier(a), Expression::Identifier(s)) if a.name == s.name);
                b.runtime_some(
                    "bind_window_scroll",
                    vec![Some(b.string(axis)), Some(get), (!same).then_some(set)],
                )
            }
            GlobalBinding::Online => b.runtime("bind_online", [set]),
            GlobalBinding::ActiveElement => b.runtime("bind_active_element", [set]),
            GlobalBinding::Focused => b.runtime(
                match tag {
                    MetadataTag::Window => "bind_window_focused",
                    MetadataTag::Document => "bind_document_focused",
                    _ => "bind_body_focused",
                },
                [set],
            ),
            GlobalBinding::Property(event) => b.runtime(
                "bind_property",
                [b.string(name), b.string(event), global(), set],
            ),
            GlobalBinding::Element => unreachable!("lowered as an element's"),
        };
        lists.after.push(after(call));
    }
}
