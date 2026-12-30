use oxc_ast::ast::Statement;
use oxc_ast_visit::Visit;
use oxc_syntax::symbol::SymbolFlags;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    CompilerNodeIdentifier, ElementKind, NodeKind, Snippet,
};
use rsvelte_typescript_tree::node_span;

use super::promises::{Child, Promises};
use super::template::Template;
use super::{EMPTY_COMMENT, R, ServerCompilationContext};
use crate::lower::builder::Runtime;
use crate::lower::snippets::{
    Place, is_dynamic_render, place, render_arguments, render_call, snippet_name, snippet_name_span,
};
use crate::lower::suspension::Suspension;
use crate::lower::unsupported;

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `SnippetBlock`: a top-level snippet that reads only module-level names is
    /// declared beside the component; any other in the block that holds it.
    pub(super) fn snippet(&mut self, identifier: CompilerNodeIdentifier) -> R<()> {
        let node = self.compiler_syntax_tree.node(identifier);
        let NodeKind::Snippet(snippet) = &node.kind else {
            unreachable!("a snippet node")
        };
        if self.clashes_with_the_script(identifier) {
            return unsupported(
                "on the server, a snippet in elements named like a `let`, `const` or class of the \
                    script",
                node_span(self.javascript.get_expression(snippet.name)),
            );
        }
        let declarations = self.snippet_declaration(snippet)?;
        let place = place(
            self.compiler_syntax_tree,
            self.res,
            self.hoistable,
            identifier,
        );
        if place == Place::Module {
            self.hoisted_snippets.extend(declarations);
        } else {
            self.snippets.extend(declarations);
        }
        Ok(())
    }

    /// Upstream declares a snippet that only elements hold in the component's function, beside a
    /// `let`, `const` or class of the instance script of its name; that output does not parse.
    fn clashes_with_the_script(&self, identifier: CompilerNodeIdentifier) -> bool {
        let tree = self.compiler_syntax_tree;
        let mut parent = tree.node(identifier).parent;
        if parent.is_none() || !self.instance_script {
            return false;
        }
        while let Some(p) = parent {
            let node = tree.node(p);
            if !matches!(&node.kind, NodeKind::Element(e) if e.kind == ElementKind::Regular) {
                return false;
            }
            parent = node.parent;
        }
        let scoping = self.res.scoping();
        self.res.snippet(identifier).is_some_and(|symbol| {
            let name = scoping.symbol_ident(symbol);
            scoping
                .get_binding(self.res.instance_scope(), name)
                .map(|other| scoping.symbol_flags(other))
                .is_some_and(|flags| {
                    flags.intersects(SymbolFlags::BlockScopedVariable | SymbolFlags::Class)
                        && !flags.contains(SymbolFlags::Ambient)
                })
        })
    }

    pub(super) fn snippet_name(&self, snippet: &Snippet) -> &'o str {
        snippet_name(self.javascript, snippet)
    }

    /// `function name($$renderer, …) {…}`, after a development build's
    /// `$.prevent_snippet_stringification(name)`.
    pub(super) fn snippet_declaration(&mut self, snippet: &Snippet) -> R<Vec<Statement<'o>>> {
        let b = self.b;
        let mut body = self.fragment(snippet.body)?;
        let mut parameters = b.formal_parameters(self.parameters(snippet.parameters));
        let blockers = (self.waits).collect(|reads| {
            reads.visit_formal_parameters(self.javascript.get_parameters(snippet.parameters));
        });
        // A parameter's default that waits holds back the destructuring too.
        if !blockers.is_empty() {
            let arguments = [crate::lower::dev::spread(b, b.id("$$args"))];
            let render = b.arrow_block(parameters, body, false);
            let render = b.statement(crate::lower::dev::call(b, render, arguments));
            let suspension = Suspension {
                awaits: false,
                blockers,
            };
            body = (self.suspended(&suspension, Child::Block, [render])).collect();
            parameters = b.formal_parameters([]);
            parameters.rest = Some(b.rest_parameter("$$args"));
        }
        parameters
            .items
            .insert(0, b.parameter(b.binding("$$renderer")));
        let mut declarations = Vec::new();
        if self.development.dev {
            let validate = b.runtime("validate_snippet_args", [b.id("$$renderer")]);
            body.insert(0, b.statement(validate));
            let name = b.id(self.snippet_name(snippet));
            let prevent = b.runtime("prevent_snippet_stringification", [name]);
            declarations.push(b.statement(prevent));
        }
        let mut declaration =
            b.function_declaration(self.snippet_name(snippet), parameters, body, false);
        if let Statement::FunctionDeclaration(function) = &mut declaration
            && let Some(id) = &mut function.id
        {
            id.span = snippet_name_span(self.javascript, snippet);
        }
        declarations.push(declaration);
        Ok(declarations)
    }

    /// Upstream `RenderTag`; a `standalone` tag is its fragment's only node, so it needs no
    /// comment to end it.
    pub(super) fn render_tag(
        &self,
        identifier: CompilerNodeIdentifier,
        standalone: bool,
        template: &mut Template<'_, 'o>,
    ) {
        let b = self.b;
        let NodeKind::Render { expression } = self.compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!("a render tag")
        };
        let (call, optional) = render_call(self.javascript.get_expression(expression));
        let mut promises = Promises::default();
        let mut lower = |e| {
            let value = self.rewrite().expression(e);
            self.promise(value, &self.waits.of_expression(e), &mut promises)
        };
        let mut callee = lower(call.callee.get_inner_expression());
        if self.development.dev && is_dynamic_render(self.res, call) {
            let mut validated = vec![callee];
            validated.extend(optional.then(|| b.boolean(true)));
            callee = b.runtime("validate_snippet", validated);
        }
        let mut arguments = vec![b.id("$$renderer")];
        arguments.extend(render_arguments(call).map(lower));
        let call = if optional {
            b.optional_call(callee, arguments)
        } else {
            b.call(callee, arguments)
        };
        // The comments around a child that waits end the tag too.
        let ends = !standalone && !promises.is_async();
        let call = [b.statement(call)];
        template.statements(self.after_promises(promises, Child::Block, call));
        if ends {
            template.text(EMPTY_COMMENT);
        }
    }
}
