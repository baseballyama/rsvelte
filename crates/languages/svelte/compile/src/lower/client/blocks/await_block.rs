use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{BindingPattern, Statement, VariableDeclarationKind};
use oxc_ast_visit::VisitMut;
use rsvelte_svelte_semantic::compiler_syntax_tree::{Children, CompilerNodeIdentifier, NodeKind};
use rsvelte_svelte_semantic::resolve::TemplateScope;
use rsvelte_typescript_tree::PatternIdentifier;

use crate::lower::async_arrow::{Body, async_arrow};
use crate::lower::builder::Runtime;
use crate::lower::client::{ClientCompilationContext, Frag, Lists, NodeVar, R};
use crate::lower::paths::bound_names;
use crate::lower::script::Read;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `AwaitBlock` (client): `$.await(node, () => promise, pending, then, catch)`.
    pub(in crate::lower::client) fn await_block(
        &mut self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) -> R<()> {
        let b = self.b;
        frag.tpl.push_comment();
        let NodeKind::Await(block) = &self.compiler_syntax_tree.node(identifier).kind else {
            unreachable!("an await block")
        };
        let suspension = (self.waits).of_block(block.expression, [block.value, block.error]);
        let promise = self.expression(block.expression);
        let promise = if suspension.awaits {
            async_arrow(b, b.parameters([]), Body::Expression(promise))
        } else {
            b.thunk(promise)
        };
        let then = match block.then() {
            Some(then) => {
                Some(self.await_branch(then, block.value, TemplateScope::Then(identifier))?)
            }
            None => None,
        };
        let catch = match block.catch() {
            Some(catch) => {
                Some(self.await_branch(catch, block.error, TemplateScope::Catch(identifier))?)
            }
            None => None,
        };
        // Upstream lowers the pending branch last.
        let pending = match block.pending() {
            Some(pending) => {
                let body = self.fragment(pending)?;
                self.anchor_arrow(body)
            }
            None => b.null(),
        };
        let call = b.runtime_some(
            "await",
            vec![Some(node.id(b)), Some(promise), Some(pending), then, catch],
        );
        let start = self.compiler_syntax_tree.node(identifier).span.start_offset;
        let statement = self.svelte_meta(call, start, "await", None);
        l.initializer.push(if suspension.is_async() {
            // The block itself shows that it awaits, so nothing waits for the promise.
            let blockers = self.waits.array(b, &suspension.blockers);
            let render = b.arrow_block(b.parameters([node.name()]), [statement], false);
            b.statement(b.runtime("async", [node.id(b), blockers, b.array([]), render]))
        } else {
            statement
        });
        Ok(())
    }

    /// A `{:then}` or `{:catch}` branch: its value is read from a derived, and a destructured
    /// one from `$$source` through one derived per name.
    fn await_branch(
        &mut self,
        body: Children,
        value: Option<PatternIdentifier>,
        scope: TemplateScope,
    ) -> R<oxc_ast::ast::Expression<'o>> {
        let b = self.b;
        let outer = self.scope;
        if let Some(scope) = self.res.template_scope(scope) {
            self.scope = scope;
        }
        let mut parameters = vec![b.parameter(b.binding("$$anchor"))];
        let mut declarations = Vec::new();
        let mut symbols = Vec::new();
        if let Some(value) = value {
            let pattern = &self.javascript.get_pattern(value).pattern;
            if let BindingPattern::BindingIdentifier(id) = pattern {
                // Upstream's parameter is the name as written.
                parameters.push(b.parameter(b.binding_at(&id.name, id.span)));
                symbols.push(id.symbol_id());
            } else {
                parameters.push(b.parameter(b.binding("$$source")));
                declarations = self.await_destructure(pattern, &mut symbols);
            }
            for &symbol in &symbols {
                self.reads.insert(symbol, Read::Get);
            }
        }
        let fragment = self.fragment(body);
        for symbol in &symbols {
            self.reads.remove(symbol);
        }
        self.scope = outer;
        declarations.extend(fragment?);
        Ok(b.arrow_block(b.formal_parameters(parameters), declarations, false))
    }

    /// Upstream `create_derived_block_argument` for a pattern.
    fn await_destructure(
        &mut self,
        pattern: &BindingPattern<'_>,
        symbols: &mut Vec<oxc_semantic::SymbolId>,
    ) -> Vec<Statement<'o>> {
        let b = self.b;
        let mut names = Vec::new();
        bound_names(pattern, false, &mut |binding, _| names.push(binding));
        for binding in &names {
            symbols.push(binding.symbol_id());
            self.reads.insert(binding.symbol_id(), Read::Plain);
        }
        let mut cloned = pattern.clone_in_with_semantic_ids(b.allocator());
        self.rewriter().visit_binding_pattern(&mut cloned);
        // Upstream reads and declares each name as written.
        let object = b.object(
            names
                .iter()
                .map(|n| b.init(&n.name, b.id_at(&n.name, n.span))),
        );
        let source = b.runtime("get", [b.id("$$source")]);
        let body = vec![
            b.declaration(
                VariableDeclarationKind::Var,
                [b.declarator(cloned, Some(source))],
            ),
            b.return_(Some(object)),
        ];
        let derived = b.runtime("derived", [b.arrow_block(b.parameters([]), body, false)]);
        let mut declarations =
            vec![b.declare(VariableDeclarationKind::Var, "$$value", Some(derived))];
        for binding in names {
            let value = b.runtime("get", [b.id("$$value")]);
            let read = b.member_at(value, &binding.name, binding.span);
            let derived = b.runtime("derived", [b.thunk(read)]);
            let name = b.binding_at(&binding.name, binding.span);
            declarations.push(b.declaration(
                VariableDeclarationKind::Var,
                [b.declarator(name, Some(derived))],
            ));
        }
        declarations
    }
}
