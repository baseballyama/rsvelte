use oxc_allocator::{CloneIn, GetAllocator};
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use super::{ClientCompilationContext, Frag, Lists, NodeVar, R};
use crate::lower::attributes::single_expression;
use crate::lower::builder::Runtime;
use crate::lower::snippets::snippet_name_span;

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn boundary(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        let b = self.b;
        let tree = self.compiler_syntax_tree;
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            unreachable!("a boundary element")
        };
        let mut properties = Vec::new();
        for attribute in tree.attributes(element.attributes) {
            let expression =
                single_expression(&attribute.value).expect("boundary attributes are validated");
            let value = self.expression(expression);
            let name = attribute.name.text(self.source_text);
            let property = if self.an.meta(expression).has_state {
                b.getter(name, value)
            } else {
                b.init(name, value)
            };
            properties.push(property);
        }
        // Upstream declares the boundary's `{@const}`s in its body and again in each of its
        // snippets, which may read them.
        let mut consts = Lists::default();
        for &child in tree.children(element.children) {
            if let NodeKind::Const { .. } = tree.node(child).kind {
                self.const_tag(child, &mut consts);
            }
        }
        let consts = consts.consts;
        let mut declarations = Vec::new();
        for &child in &self.plan.fragment(element.children).hoisted {
            if let NodeKind::Snippet(snippet) = &tree.node(child).kind {
                // Only the declarations, not a development build's reads of them.
                let leading = consts
                    .iter()
                    .filter(|s| matches!(s, oxc_ast::ast::Statement::VariableDeclaration(_)))
                    .map(|s| s.clone_in_with_semantic_ids(b.allocator()));
                declarations.push(self.snippet_declaration_after(snippet, leading.collect())?);
                let name = self.snippet_name(snippet);
                if matches!(name, "failed" | "pending") {
                    // Upstream's prop is the snippet's name as written.
                    let span = snippet_name_span(self.javascript, snippet);
                    properties.push(b.init(name, b.id_at(name, span)));
                }
            }
        }
        let props = b.object(properties);
        let mut body = consts;
        body.extend(self.fragment_without(element.children, |kind| {
            matches!(kind, NodeKind::Snippet(_) | NodeKind::Const { .. })
        })?);
        let callback = b.arrow_block(b.parameters(["$$anchor"]), body, false);
        let statement = b.statement(b.runtime("boundary", [node.id(b), props, callback]));
        let statement = if declarations.is_empty() {
            statement
        } else {
            declarations.push(statement);
            b.block(declarations)
        };
        frag.tpl.push_comment();
        lists.initializer.push(statement);
        Ok(())
    }
}
