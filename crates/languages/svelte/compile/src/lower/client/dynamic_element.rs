use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{Expression, Statement};
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, AttributeValue, CompilerNodeIdentifier, NodeKind,
};

use super::{ClientCompilationContext, Frag, Lists, NodeVar, R};
use crate::lower::attributes::{DynamicTag, dynamic_tag, is_behaviour, single_expression};
use crate::lower::builder::Runtime;
use crate::lower::suspension::Suspension;
use crate::render_plan::Namespace;

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn dynamic_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("an element")
        };
        let attributes = tree.attributes(element.attributes);
        let tag = &tree.attributes[element.this.expect("dynamic tag is validated")];
        let (tag, suspension) = match dynamic_tag(&tag.value) {
            DynamicTag::Text(tag) => (b.string(&tag), Suspension::default()),
            DynamicTag::Expression(e) => (self.expression(e), self.suspension(e)),
        };
        let (tag, awaited) = self.awaited(&suspension, tag, "$$tag");
        let get_tag = b.thunk(tag);
        let name = NodeVar::bare(self.names.generate("$$element"));
        let mut inner = Lists::default();
        let directives =
            self.element_directives(identifier, attributes, "svelte:element", &name, None);
        inner.initializer.extend(directives.initializer);
        let classes: Vec<_> = attributes
            .iter()
            .filter(|a| matches!(a.value, AttributeValue::Class(_)))
            .collect();
        let mut element_frag = Frag::default();
        let mut actual = attributes.iter().filter(|a| {
            !is_behaviour(&a.value)
                && !matches!(a.value, AttributeValue::Bind(_) | AttributeValue::Class(_))
        });
        let first = actual.next();
        if let Some(attribute) = first {
            let name_text = attribute.name.text(self.source_text);
            if actual.next().is_none()
                && name_text.eq_ignore_ascii_case("class")
                && matches!(attribute.value, AttributeValue::Static(_))
            {
                self.set_class(
                    identifier,
                    &name,
                    Some(attribute),
                    &classes,
                    &mut element_frag.memo,
                    &mut inner,
                );
            } else {
                self.attribute_effect(
                    identifier,
                    "svelte:element",
                    attributes,
                    &name,
                    false,
                    &mut inner,
                );
            }
        }
        if first.is_none() && (!classes.is_empty() || self.an.scoped[identifier]) {
            self.set_class(
                identifier,
                &name,
                None,
                &classes,
                &mut element_frag.memo,
                &mut inner,
            );
        }
        inner.after.extend(directives.after);
        let mut body = inner.initializer;
        if !inner.update.is_empty() {
            body.push(self.render_statement(&mut element_frag, inner.update));
        }
        body.extend(inner.after);
        body.extend(self.fragment(element.children)?);
        let callback = (!body.is_empty())
            .then(|| b.arrow_block(b.parameters([name.name(), "$$anchor"]), body, false));
        let plan = self.plan.named(identifier);
        let namespace = self.dynamic_namespace(attributes, plan);
        let location = self.location(tree.node(identifier).span.start_offset, false);
        let mut statements = if location.is_some() {
            self.tag_checks(&get_tag, !tree.children(element.children).is_empty())
        } else {
            Vec::new()
        };
        let call = b.runtime_some(
            "element",
            vec![
                Some(node.id(b)),
                Some(get_tag),
                Some(b.boolean(plan == Namespace::Svg)),
                callback,
                namespace,
                location,
            ],
        );
        frag.tpl.push_comment();
        statements.push(b.statement(call));
        lists.initializer.push(if suspension.is_async() {
            self.suspended(node, &suspension, awaited, "$$tag", statements)
        } else {
            super::single_or_block(b, statements)
        });
        Ok(())
    }

    /// A development build's checks of the tag `get_tag` reads: that it is a valid one, and for
    /// one with children, not a void element's.
    fn tag_checks(&self, get_tag: &Expression<'o>, has_children: bool) -> Vec<Statement<'o>> {
        let b = self.b;
        let validate = |method| b.statement(b.runtime(method, [get_tag.clone_in(b.allocator())]));
        let mut checks = vec![validate("validate_dynamic_element_tag")];
        if has_children {
            checks.push(validate("validate_void_dynamic_element"));
        }
        checks
    }

    /// The namespace `$.element` creates the element in: its `xmlns` expression, or the
    /// `MathML` one for a `MathML` element.
    fn dynamic_namespace(
        &self,
        attributes: &[Attribute],
        plan: Namespace,
    ) -> Option<Expression<'o>> {
        let b = self.b;
        let namespace = attributes.iter().find(|a| {
            a.name.text(self.source_text) == "xmlns"
                && !matches!(a.value, AttributeValue::Static(_))
        });
        let value = namespace
            .map(|a| self.expression(single_expression(&a.value).expect("a namespace expression")))
            .or_else(|| {
                (plan == Namespace::Mathml).then(|| b.string("http://www.w3.org/1998/Math/MathML"))
            })?;
        Some(b.arrow(b.parameters([]), value))
    }
}
