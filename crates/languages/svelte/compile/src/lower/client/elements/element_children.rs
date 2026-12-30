use oxc_ast::ast::{Argument, Expression, Statement};
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use crate::lower::attributes::lowercase;
use crate::lower::builder::Runtime;
use crate::lower::client::{ClientCompilationContext, Frag, Lists, NodeVar, Prev, R};
use crate::render_plan::Item;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// The children half of upstream `RegularElement`, under the element's whitespace rule;
    /// `child` holds the declarations they share.
    pub(super) fn element_children(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        mut child: Lists<'o>,
    ) -> R<Lists<'o>> {
        let b = self.b;
        let compiler_syntax_tree = self.compiler_syntax_tree;
        let NodeKind::Element(el) = &compiler_syntax_tree.node(identifier).kind else {
            unreachable!()
        };
        let cleaned = self.plan.fragment(el.children);
        let items = &cleaned.items;
        self.hoisted_elements(&cleaned.hoisted, frag, &mut child)?;
        // A custom renderer has no `textContent`.
        let use_text_content = !self.has_custom_renderer()
            && items.iter().all(|i| match i {
                Item::Text { .. } => true,
                Item::Expression(e) => !self.may_change(*e),
                Item::Node(_) | Item::Comment => false,
            })
            && items.iter().any(|i| matches!(i, Item::Expression(_)));
        if use_text_content {
            let (value, _) = self.template_chunk(items, &mut frag.memo, false);
            let empty = matches!(&value, Expression::StringLiteral(s) if s.value.is_empty());
            if !empty {
                let target = b.member(node.id(b), "textContent");
                child
                    .initializer
                    .push(b.statement(b.assign_member(target, value)));
            }
        } else if compiler_syntax_tree.is_customizable_select(el, self.source_text) {
            let tag = lowercase(el.name.text(self.source_text));
            let namespace = self.plan.namespace(identifier);
            let content = self.customizable_select(items, node, &tag, namespace, frag)?;
            child.initializer.push(content);
        } else {
            // Upstream points the hydration cursor into a `<template>`'s content.
            let content =
                !self.has_custom_renderer() && el.name.text(self.source_text) == "template";
            if content {
                child
                    .initializer
                    .push(b.statement(b.runtime("hydrate_template", [node.id(b)])));
            }
            let needs_reset = content
                || items.iter().any(|i| match i {
                    Item::Text { .. } => false,
                    Item::Expression(_) | Item::Comment => true,
                    Item::Node(n) => !self.is_static_element(*n),
                });
            self.process_children(
                items,
                Prev::Call {
                    method: "child",
                    of: node.to_owned(),
                    content,
                },
                true,
                frag,
                &mut child,
            )?;
            if needs_reset && !self.fold_reset_into_child(&mut child.initializer, node) {
                child
                    .initializer
                    .push(b.statement(b.runtime("reset", [node.id(b)])));
            }
        }
        Ok(child)
    }

    /// Upstream `fold_reset_into_child`: `var x = $.child(el)` + `$.reset(el)` →
    /// `$.only_child(el)`.
    fn fold_reset_into_child(&self, initializer: &mut [Statement<'o>], node: &NodeVar) -> bool {
        let Some(Statement::VariableDeclaration(declaration)) = initializer.last_mut() else {
            return false;
        };
        let [declarator] = declaration.declarations.as_mut_slice() else {
            return false;
        };
        let Some(Expression::CallExpression(call)) = &mut declarator.init else {
            return false;
        };
        let first_is_node = matches!(
            call.arguments.first(),
            Some(Argument::Identifier(a)) if a.name == node.name()
        );
        let Expression::StaticMemberExpression(callee) = &mut call.callee else {
            return false;
        };
        let is_child = matches!(&callee.object, Expression::Identifier(o) if o.name == "$")
            && callee.property.name == "child";
        if !is_child || !first_is_node {
            return false;
        }
        callee.property.name = self.b.str("only_child").into();
        true
    }
}
