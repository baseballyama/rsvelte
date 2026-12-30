use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use super::promises::{Child, Promises};
use super::template::Template;
use super::{R, ServerCompilationContext};
use crate::lower::attributes::{DynamicTag, dynamic_tag};
use crate::lower::builder::Runtime;
use crate::lower::suspension::Suspension;

impl<'o> ServerCompilationContext<'_, 'o> {
    pub(super) fn dynamic_element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("an element")
        };
        let attributes = tree.attributes(element.attributes);
        let tag = &tree.attributes[element.this.expect("dynamic tag is validated")];
        let suspension = match dynamic_tag(&tag.value) {
            DynamicTag::Text(_) => Suspension::default(),
            DynamicTag::Expression(e) => self.suspension(e),
        };
        let mut tag = match dynamic_tag(&tag.value) {
            DynamicTag::Text(tag) => b.string(&tag),
            DynamicTag::Expression(e) => self.expression(e),
        };
        let mut element_statements = Vec::new();
        // A development build reads the tag once, as it validates it and then renders it.
        if self.development.dev {
            let mut checks = Vec::new();
            if !matches!(tag, Expression::Identifier(_)) {
                let name = self.names.generate("$$tag");
                checks.push(b.const_(&name, tag));
                tag = b.id(&name);
            }
            let validate = |method| {
                let thunk = b.thunk(tag.clone_in(b.allocator()));
                b.statement(b.runtime(method, [thunk]))
            };
            checks.push(validate("validate_dynamic_element_tag"));
            if !tree.children(element.children).is_empty() {
                checks.push(validate("validate_void_dynamic_element"));
            }
            // A tag that waits has no value before the element's own child runs.
            if suspension.is_async() {
                element_statements = checks;
            } else {
                self.snippets.append(&mut checks);
            }
        }
        let mut promises = Promises::default();
        let mut pieces = Template::new(b);
        self.element_attributes(
            identifier,
            "svelte:element",
            attributes,
            &mut promises,
            &mut pieces,
        );
        let statements = pieces.finish();
        let attributes =
            (!statements.is_empty()).then(|| b.arrow_block(b.parameters([]), statements, false));
        let statements = self.fragment(element.children)?;
        let children =
            (!statements.is_empty()).then(|| b.arrow_block(b.parameters([]), statements, false));
        let start = tree.node(identifier).span.start_offset;
        let push = self.push_element(tag.clone_in(b.allocator()), start);
        let call = b.runtime_some(
            "element",
            vec![Some(b.id("$$renderer")), Some(tag), attributes, children],
        );
        element_statements.extend(push);
        let call = [b.statement(call)];
        element_statements.extend(self.after_promises(promises, Child::Inline, call));
        element_statements.extend(self.pop_element());
        template.statements(self.suspended(&suspension, Child::Block, element_statements));
        Ok(())
    }
}
