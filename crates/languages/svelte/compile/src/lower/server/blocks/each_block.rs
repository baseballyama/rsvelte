use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{
    BinaryOperator, ForStatementInit, SimpleAssignmentTarget, Statement, UpdateOperator,
    VariableDeclarationKind,
};
use oxc_ast_visit::VisitMut;
use oxc_span::SPAN;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use crate::lower::builder::Runtime;
use crate::lower::server::promises::Child;
use crate::lower::server::template::Template;
use crate::lower::server::{BLOCK_CLOSE, BLOCK_OPEN, BLOCK_OPEN_ELSE, R, ServerCompilationContext};

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `EachBlock` (server).
    pub(in crate::lower::server) fn each_block(
        &mut self,
        identifier: CompilerNodeIdentifier,
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let (compiler_syntax_tree, javascript, b) =
            (self.compiler_syntax_tree, self.javascript, self.b);
        let NodeKind::Each(each) = &compiler_syntax_tree.node(identifier).kind else {
            unreachable!()
        };
        let context = each.context.map(|c| {
            let mut context =
                (javascript.get_pattern(c).pattern).clone_in_with_semantic_ids(b.allocator());
            self.rewrite().visit_binding_pattern(&mut context);
            context
        });
        let collection = self.expression(each.collection);
        let named = each.index.map(|i| {
            javascript
                .get_pattern(i)
                .pattern
                .get_binding_identifier()
                .expect("an `{#each}` index is an identifier")
        });
        // A group reads the index by a name of its own, which the body declares as the index.
        let index = match named {
            Some(i) if !self.group_each.contains(&identifier) => i.name.to_string(),
            _ => self.each_index[&identifier].clone(),
        };
        let array_id = self.names.unique("each_array");
        let array_declaration = b.const_(&array_id, b.runtime("ensure_array_like", [collection]));

        let mut body: Vec<_> = (context.into_iter())
            .map(|context| {
                let element = b.computed(b.id(&array_id), b.id(&index));
                b.declaration(
                    VariableDeclarationKind::Let,
                    [b.declarator(context, Some(element))],
                )
            })
            .collect();
        if let Some(i) = named
            && i.name.as_str() != index
        {
            body.push(b.let_(&i.name, Some(b.id(&index))));
        }
        body.extend(self.fragment(each.body)?);

        let for_loop = self.each_loop(&index, &array_id, body);

        let block = if let Some(f) = each.fallback {
            let open = self.push_literal(BLOCK_OPEN);
            let fallback = self.fragment(f)?;
            let fallback = self.prepend_block_marker(fallback, BLOCK_OPEN_ELSE);
            let test = b.binary(
                b.member(b.id(&array_id), "length"),
                BinaryOperator::StrictInequality,
                b.number(0.0),
            );
            let statement = b.if_(test, b.block([open, for_loop]), Some(fallback));
            [array_declaration, statement]
        } else {
            template.text(BLOCK_OPEN);
            [array_declaration, for_loop]
        };
        let suspension = self.waits.of_block(each.collection, [each.context]);
        template.statements(self.suspended(&suspension, Child::Block, block));
        template.text(BLOCK_CLOSE);
        Ok(())
    }

    /// `for (let i = 0, $$length = array.length; i < $$length; i++) { … }`.
    fn each_loop(&self, index: &str, array_id: &str, body: Vec<Statement<'o>>) -> Statement<'o> {
        let b = self.b;
        let Statement::VariableDeclaration(initializer) = b.declaration(
            VariableDeclarationKind::Let,
            [
                b.declarator(b.binding(index), Some(b.number(0.0))),
                b.declarator(
                    b.binding("$$length"),
                    Some(b.member(b.id(array_id), "length")),
                ),
            ],
        ) else {
            unreachable!("a variable declaration")
        };
        let test = b.binary(b.id(index), BinaryOperator::LessThan, b.id("$$length"));
        let target =
            SimpleAssignmentTarget::new_assignment_target_identifier(SPAN, b.str(index), b);
        let update = oxc_ast::ast::Expression::new_update_expression(
            SPAN,
            UpdateOperator::Increment,
            false,
            target,
            b,
        );
        Statement::new_for_statement(
            SPAN,
            Some(ForStatementInit::VariableDeclaration(initializer)),
            Some(test),
            Some(update),
            b.block(body),
            b,
        )
    }
}
