use std::borrow::Cow;

use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::Expression;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    AttributeValue, CompilerNodeIdentifier, Element, ElementKind, NodeKind,
};
use rsvelte_svelte_syntax::parse::is_void;

use crate::lower::attributes::lowercase;
use crate::lower::server::promises::{Child, Promises};
use crate::lower::server::special::Hoisted;
use crate::lower::server::template::Template;
use crate::lower::server::{EMPTY_COMMENT, R, ServerCompilationContext};

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `RegularElement` + `build_element_attributes` (server, no spread).
    pub(in crate::lower::server) fn element(
        &mut self,
        identifier: CompilerNodeIdentifier,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let compiler_syntax_tree = self.compiler_syntax_tree;
        let NodeKind::Element(el) = &compiler_syntax_tree.node(identifier).kind else {
            unreachable!()
        };
        if el.kind != ElementKind::Regular {
            return self.special_element(identifier, template);
        }
        let name = el.name.text(self.source_text);
        let tag = if self.plan.namespace(identifier) == crate::render_plan::Namespace::Html {
            lowercase(name)
        } else {
            Cow::Borrowed(name)
        };
        let select_special = tag == "select"
            && compiler_syntax_tree
                .attributes(el.attributes)
                .iter()
                .any(|a| match a.value {
                    AttributeValue::Spread(_) => true,
                    AttributeValue::Attach(_) | AttributeValue::Class(_) => false,
                    _ => {
                        let name = a.name.text(self.source_text);
                        name == "value" || name.eq_ignore_ascii_case("defaultvalue")
                    }
                });
        if select_special || tag == "option" {
            return self.select_element(identifier, el, &tag, template);
        }
        if let Some(text) = self.raw_text(&tag, el) {
            // Upstream pushes a `<script>` or `<style>` as a statement of its own.
            let mut own = Template::new(self.b);
            own.text_fmt(format_args!("<{tag}"));
            let attributes = compiler_syntax_tree.attributes(el.attributes);
            let mut promises = Promises::default();
            self.element_attributes(identifier, &tag, attributes, &mut promises, &mut own);
            own.text_fmt(format_args!(">{text}</{tag}>"));
            let element = self.after_promises(promises, Child::Inline, own.finish());
            template.statements(element);
            return Ok(());
        }
        let declares = self.holds_declaration(el);
        if !declares && !self.waits.suspends() {
            let body = self.open_tag(identifier, el, &tag, &mut Promises::default(), template);
            return self.content(identifier, el, &tag, body, template);
        }
        let mut promises = Promises::default();
        let mut own = Template::new(self.b);
        let body = self.open_tag(identifier, el, &tag, &mut promises, &mut own);
        if !declares && !promises.is_async() {
            template.continue_with(own);
            return self.content(identifier, el, &tag, body, template);
        }
        let mut block = self.declaring(|sx| {
            sx.content(identifier, el, &tag, body, &mut own)?;
            Ok(own.finish())
        })?;
        // Upstream renders an element that holds a declaration tag in a block of its own.
        if declares {
            block = vec![self.b.block(block)];
        }
        template.statements(self.after_promises(promises, Child::Inline, block));
        Ok(())
    }

    /// Whether the children of `el` declare names, which only they see.
    pub(super) fn holds_declaration(&self, el: &Element) -> bool {
        let tree = self.compiler_syntax_tree;
        (tree.children(el.children).iter())
            .any(|&child| matches!(tree.node(child).kind, NodeKind::Declaration { .. }))
    }
}

impl<'o> ServerCompilationContext<'_, 'o> {
    /// The text of a `<script>` or `<style>`, which upstream writes as it is.
    fn raw_text(&self, tag: &str, el: &Element) -> Option<&'o str> {
        if !matches!(tag, "script" | "style") {
            return None;
        }
        match self.compiler_syntax_tree.children(el.children) {
            [] => Some(""),
            &[only] => match &self.compiler_syntax_tree.node(only).kind {
                NodeKind::Text { raw, .. } => Some(raw.text(self.source_text)),
                _ => None,
            },
            _ => None,
        }
    }
}

impl<'o> ServerCompilationContext<'_, 'o> {
    /// The element's opening tag; returns the body a binding or a value gives it.
    fn open_tag(
        &self,
        identifier: CompilerNodeIdentifier,
        el: &Element,
        tag: &str,
        promises: &mut Promises<'o>,
        template: &mut Template<'_, 'o>,
    ) -> Option<Expression<'o>> {
        let attributes = self.compiler_syntax_tree.attributes(el.attributes);
        let body = self.element_body(tag, attributes, promises);
        template.text_fmt(format_args!("<{tag}"));
        self.element_attributes(identifier, tag, attributes, promises, template);
        template.text(if is_void(tag) { "/>" } else { ">" });
        body
    }

    /// The element's children and closing tag.
    fn content(
        &mut self,
        identifier: CompilerNodeIdentifier,
        el: &Element,
        tag: &str,
        body: Option<Expression<'o>>,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let compiler_syntax_tree = self.compiler_syntax_tree;
        let start = compiler_syntax_tree.node(identifier).span.start_offset;
        let push = self.push_element(self.b.string(tag), start);

        let cleaned = self.plan.fragment(el.children);
        self.hoisted_elements(&cleaned.hoisted, (Hoisted::All, |_| false), template)?;
        template.optional(push);
        if let Some(body) = body {
            // Upstream renders the children only when the bound content is empty.
            let b = self.b;
            let id = if let Expression::Identifier(_) = body {
                body
            } else {
                let name = self.names.generate("$$body");
                template.statement(b.const_(&name, body));
                b.id(&name)
            };
            let mut children = Template::new(b);
            self.process_children(&cleaned.items, &mut children)?;
            let mut content = Template::new(b);
            content.expression(id.clone_in(b.allocator()));
            let (content, children) = (content.finish(), children.finish());
            template.statement(b.if_(id, b.block(content), Some(b.block(children))));
        } else {
            self.process_children(&cleaned.items, template)?;
            // The hydration marker of rich content, which upstream puts after it.
            if matches!(tag, "optgroup" | "select")
                && compiler_syntax_tree.is_customizable_select(el, self.source_text)
            {
                template.text(EMPTY_COMMENT);
            }
        }
        if !is_void(tag) {
            template.text_fmt(format_args!("</{tag}>"));
        }
        template.optional(self.pop_element());
        Ok(())
    }
}
