mod parameters;

use oxc_ast::ast::{Statement, VariableDeclarationKind};
use oxc_ast_visit::Visit;
pub(super) use parameters::Hooks;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind, Snippet};

use super::{ClientCompilationContext, Frag, Lists, Memo, NodeVar, R};
use crate::lower::builder::Runtime;
use crate::lower::snippets::{
    Place, is_dynamic_render, place, render_arguments, render_call, snippet_name, snippet_name_span,
};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `SnippetBlock`: a top-level snippet is declared beside the component, so that the
    /// script can read it; any other in the block that holds it.
    pub(super) fn snippet(&mut self, identifier: CompilerNodeIdentifier) -> R<()> {
        let node = self.compiler_syntax_tree.node(identifier);
        let NodeKind::Snippet(snippet) = &node.kind else {
            unreachable!("a snippet node")
        };
        let declaration = self.snippet_declaration(snippet)?;
        let place = place(
            self.compiler_syntax_tree,
            self.res,
            self.hoistable,
            identifier,
        );
        match place {
            Place::Block => self.snippets.push(declaration),
            Place::Module => self.module_snippets.push(declaration),
            Place::Instance => self.instance_snippets.push(declaration),
        }
        Ok(())
    }

    pub(super) fn snippet_name(&self, snippet: &Snippet) -> &'o str {
        snippet_name(self.javascript, snippet)
    }

    /// `const name = ($$anchor, …) => {…}`.
    pub(super) fn snippet_declaration(&mut self, snippet: &Snippet) -> R<Statement<'o>> {
        self.snippet_declaration_after(snippet, Vec::new())
    }

    /// [`Self::snippet_declaration`] with `leading` first in the snippet's body.
    pub(super) fn snippet_declaration_after(
        &mut self,
        snippet: &Snippet,
        mut leading: Vec<Statement<'o>>,
    ) -> R<Statement<'o>> {
        let b = self.b;
        let saved_scope = self.scope;
        let parameters = self.snippet_parameters(snippet);
        let body = self.fragment(snippet.body);
        self.scope = saved_scope;
        for (symbol, read) in parameters.saved_reads {
            if let Some(read) = read {
                self.reads.insert(symbol, read);
            } else {
                self.reads.remove(&symbol);
            }
        }
        let dev = self.development.dev;
        if dev {
            // A development build checks that the snippet is called as one.
            let arguments = crate::lower::dev::spread(b, b.id("arguments"));
            let validate = b.member(b.id("$"), "validate_snippet_args");
            leading.push(b.statement(crate::lower::dev::call(b, validate, [arguments])));
        }
        let mut inner = parameters.declarations;
        inner.extend(body?);
        let waited = (self.waits).collect(|reads| {
            reads.visit_formal_parameters(self.javascript.get_parameters(snippet.parameters));
        });
        match self.blockers(&waited) {
            Some(blockers) => {
                let render = self.anchor_arrow(inner);
                let arguments = [b.id("$$anchor"), blockers, b.void0(), render];
                leading.push(b.statement(b.runtime("async", arguments)));
                leading.push(b.statement(b.runtime("next", [])));
            }
            None => leading.extend(inner),
        }
        let declarations = leading;
        let parameters = b.formal_parameters(parameters.arguments);
        // `arguments` needs a function, not an arrow.
        let callback = if dev {
            let function = b.function_expression(None, parameters, declarations, false);
            b.runtime("wrap_snippet", [b.id(&self.component_name), function])
        } else {
            b.arrow_block(parameters, declarations, false)
        };
        let callback = super::renderer::snippet(b, self.renderer, callback);
        let name = b.binding_at(
            self.snippet_name(snippet),
            snippet_name_span(self.javascript, snippet),
        );
        Ok(b.declaration(
            VariableDeclarationKind::Const,
            [b.declarator(name, Some(callback))],
        ))
    }

    /// Upstream `RenderTag`: a snippet that may change is read through `$.snippet`.
    pub(super) fn render_tag(
        &self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        standalone: bool,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) {
        let b = self.b;
        let NodeKind::Render { expression } = self.compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!("a render tag")
        };
        frag.tpl.push_comment();
        let (call, optional) = render_call(self.javascript.get_expression(expression));
        // Upstream memoizes an argument that calls a function, so each read does not call it.
        let mut memo = Memo::derived();
        let metadata = self.an.render_arguments(expression);
        let mut arguments = Vec::with_capacity(call.arguments.len());
        for (index, argument) in render_arguments(call).enumerate() {
            let value = self.rewrite(argument);
            let value = self.memoize_argument(&mut memo, argument, metadata[index], value);
            arguments.push(b.thunk(value));
        }
        let source = call.callee.get_inner_expression();
        let mut callee = self.rewrite(source);
        // Upstream leaves this `await` in the snippet's getter, which does not parse.
        let suspension = self.waits.of_expression(source);
        if suspension.awaits {
            callee = self.memoize_built(&mut memo, &suspension, callee);
        }
        let callee = self.validated_snippet(callee);
        let anchor = node.id(b);
        let call = if is_dynamic_render(self.res, call) {
            let callee = if optional {
                b.logical(
                    callee,
                    oxc_ast::ast::LogicalOperator::Coalesce,
                    b.member(b.id("$"), "noop"),
                )
            } else {
                callee
            };
            let mut list = vec![anchor, b.thunk(callee)];
            list.extend(arguments);
            b.runtime("snippet", list)
        } else {
            let list: Vec<_> = std::iter::once(anchor).chain(arguments).collect();
            if optional {
                b.optional_call(callee, list)
            } else {
                b.call(callee, list)
            }
        };
        let callee_span = oxc_span::GetSpan::span(
            render_call(self.javascript.get_expression(expression))
                .0
                .callee
                .get_inner_expression(),
        );
        let name = &self.source_text[callee_span.start as usize..callee_span.end as usize];
        let start = self.compiler_syntax_tree.node(identifier).span.start_offset;
        let render = self.svelte_meta(call, start, "render", Some(("snippetName", name)));
        let suspends = memo.suspends();
        let statements = self.memoized(memo, node, node.name(), vec![render], 0, standalone);
        // One that waits is followed by `$.next()`, which needs no block.
        if suspends {
            lists.initializer.extend(statements);
        } else {
            lists
                .initializer
                .push(super::single_or_block(b, statements));
        }
    }
}
