use rsvelte_svelte_semantic::compiler_syntax_tree::{
    AttributeValue, CompilerNodeIdentifier, ElementKind, MetadataTag, NodeKind, Part, StyleValue,
};

use super::{ClientCompilationContext, Frag, Lists, NodeVar, R};
use crate::lower::attributes::event_attribute;
use crate::lower::builder::Runtime;
use crate::lower::unsupported;

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn hoisted_elements(
        &mut self,
        identifiers: &[CompilerNodeIdentifier],
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        for &identifier in identifiers {
            self.hoisted_element(identifier, frag, lists)?;
        }
        Ok(())
    }

    /// A node `clean_nodes` hoists: a snippet, or a special element with no place in the markup.
    pub(super) fn hoisted_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        match self.compiler_syntax_tree.node(identifier).kind {
            NodeKind::Snippet(_) => return self.snippet(identifier),
            NodeKind::Const { .. } => {
                self.const_tag(identifier, lists);
                return Ok(());
            }
            NodeKind::Declaration { declaration } => {
                self.declaration_tag(identifier, declaration, lists);
                return Ok(());
            }
            // The tags the markup writes are items of their region, so this is an inspection.
            NodeKind::Expression { expression } => {
                let b = self.b;
                let call = self.expression(expression);
                let blockers = self.blockers(&self.suspension(expression).blockers);
                lists.initializer.push(match blockers {
                    Some(blockers) => self.effect_after(blockers, b.thunk(call)),
                    None => b.statement(call),
                });
                return Ok(());
            }
            NodeKind::Debug { identifiers } => {
                let b = self.b;
                let tree = self.compiler_syntax_tree;
                let body = crate::lower::debug_tag::debug_tag(
                    b,
                    tree,
                    self.javascript,
                    identifiers,
                    |e| b.runtime("snapshot", [self.expression(e)]),
                );
                let effect = b.arrow_block(b.parameters([]), body, false);
                let waited = self.waits.of_each(tree.debug_identifiers(identifiers));
                lists.initializer.push(match self.blockers(&waited) {
                    Some(blockers) => self.effect_after(blockers, effect),
                    None => b.statement(b.runtime("template_effect", [effect])),
                });
                return Ok(());
            }
            _ => {}
        }
        self.special_element(identifier, &NodeVar::bare(""), frag, lists)
    }

    pub(super) fn special_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("special elements are elements")
        };
        match element.kind {
            ElementKind::Metadata(Some(MetadataTag::Head)) => {
                let body = self.fragment(element.children)?;
                let callback = b.arrow_block(b.parameters(["$$anchor"]), body, false);
                let hash = b.string(
                    self.identity
                        .head_hash
                        .as_deref()
                        .expect("a head has an identity"),
                );
                // Upstream maps `$.head` to the element's name.
                let name = oxc_span::Span::new(element.name.start_offset, element.name.end_offset);
                let head = b.runtime_at("head", name, [hash, callback]);
                lists.initializer.push(b.statement(head));
            }
            ElementKind::Title => {
                let inspections = &self.plan.fragment(element.children).hoisted;
                self.hoisted_elements(inspections, frag, lists)?;
                self.title(element, lists);
            }
            ElementKind::Metadata(Some(
                tag @ (MetadataTag::Window | MetadataTag::Document | MetadataTag::Body),
            )) => {
                let target = &NodeVar::bare(match tag {
                    MetadataTag::Window => "$.window",
                    MetadataTag::Document => "$.document",
                    _ => "$.document.body",
                });
                for attribute in tree.attributes(element.attributes) {
                    if matches!(attribute.value, AttributeValue::On { .. }) {
                        let call = self.event_directive(attribute, target, true, lists);
                        lists.initializer.push(self.b.statement(call));
                    } else if let Some(handler) = event_attribute(self.source_text, attribute) {
                        self.event_on(
                            attribute.name.text(self.source_text),
                            handler,
                            target,
                            false,
                            lists,
                        );
                    } else if let AttributeValue::Use { action, argument } = attribute.value {
                        lists
                            .initializer
                            .push(self.action(action, argument, target));
                    } else if let AttributeValue::Attach(e) = attribute.value {
                        lists.initializer.push(self.attach(e, target));
                    } else if matches!(attribute.value, AttributeValue::Bind(_)) {
                        self.global_binding(
                            attribute,
                            tree.attributes(element.attributes),
                            tag,
                            lists,
                        );
                    } else if let AttributeValue::Style { value, .. } = &attribute.value {
                        // Upstream sets no style here, yet still reads each `{…}` as a statement.
                        let mut read = |e| lists.initializer.push(b.statement(self.expression(e)));
                        match &**value {
                            &StyleValue::Expression { expression, .. } => read(expression),
                            StyleValue::Interpolated(parts) => {
                                for part in parts {
                                    if let &Part::Expression { expression, .. } = part {
                                        read(expression);
                                    }
                                }
                            }
                            StyleValue::Shorthand(_)
                            | StyleValue::Empty
                            | StyleValue::Static(_) => {}
                        }
                    } else {
                        // Upstream drops a `class:` here, having no element to set.
                        lists.after.extend(self.motion(attribute, target));
                    }
                }
            }
            ElementKind::Metadata(Some(MetadataTag::Boundary)) => {
                return self.boundary(identifier, node, frag, lists);
            }
            ElementKind::Metadata(Some(MetadataTag::Element)) => {
                return self.dynamic_element(identifier, node, frag, lists);
            }
            ElementKind::Component
            | ElementKind::Metadata(Some(MetadataTag::Component | MetadataTag::SelfRef)) => {
                return self.component(identifier, node, false, frag, lists);
            }
            ElementKind::Metadata(Some(MetadataTag::Options)) => {}
            ElementKind::Metadata(Some(MetadataTag::Fragment)) => {
                let mut lets = self.let_directives(identifier, element)?;
                lists.lets.append(&mut lets);
                let body = self.fragment(element.children)?;
                lists.initializer.extend(body);
            }
            ElementKind::Slot => return self.slot_element(identifier, node, frag, lists),
            _ => return unsupported("this special element", element.name),
        }
        Ok(())
    }
}
