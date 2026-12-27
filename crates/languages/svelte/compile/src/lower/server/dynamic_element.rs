use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use super::template::Template;
use super::{R, ServerCompilationContext};
use crate::lower::attributes::{DynamicTag, dynamic_tag};
use crate::lower::builder::Runtime;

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
        let mut tag = match dynamic_tag(&tag.value) {
            DynamicTag::Text(tag) => b.string(&tag),
            DynamicTag::Expression(e) => self.expression(e),
        };
        // A development build reads the tag once, as it validates it and then renders it.
        if self.development.dev {
            if !matches!(tag, Expression::Identifier(_)) {
                let name = self.names.generate("$$tag");
                self.snippets.push(b.const_(&name, tag));
                tag = b.id(&name);
            }
            let validate = |method| {
                let thunk = b.thunk(tag.clone_in(b.allocator()));
                b.statement(b.runtime(method, [thunk]))
            };
            self.snippets.push(validate("validate_dynamic_element_tag"));
            if !tree.children(element.children).is_empty() {
                self.snippets
                    .push(validate("validate_void_dynamic_element"));
            }
        }
        let mut pieces = Template::new(b);
        self.element_attributes(identifier, "svelte:element", attributes, &mut pieces);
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
        template.optional(push);
        template.statement(b.statement(call));
        template.optional(self.pop_element());
        Ok(())
    }
}
