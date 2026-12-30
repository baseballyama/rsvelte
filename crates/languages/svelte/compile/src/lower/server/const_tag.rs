use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};
use rsvelte_typescript_tree::DeclarationIdentifier;

use super::ServerCompilationContext;
use crate::input::Target;
use crate::lower::script;

impl ServerCompilationContext<'_, '_> {
    /// Upstream `DeclarationTag` (server): declared with the fragment's `{@const}`s.
    pub(super) fn declaration_tag(
        &mut self,
        identifier: CompilerNodeIdentifier,
        declaration: DeclarationIdentifier,
    ) {
        if self.schedule(identifier, declaration) {
            return;
        }
        let declaration = self.javascript.get_declaration(declaration);
        let lowered = script::lower_declaration_tag(&mut self.rewrite(), declaration, &self.names);
        self.snippets.extend(lowered);
    }

    /// Declares the names of a declaration that waits, and assigns them in a step.
    fn schedule(
        &mut self,
        identifier: CompilerNodeIdentifier,
        declaration: DeclarationIdentifier,
    ) -> bool {
        let Some(scheduled) = self.waits.scheduled(identifier) else {
            return false;
        };
        let declaration = self.javascript.get_declaration(declaration);
        let step = script::declaration_step(&mut self.rewrite(), declaration, &self.names);
        self.snippets.extend(step.declared);
        (self.steps).push(self.b, &self.waits, Target::Server, scheduled, step.run);
        true
    }

    /// Upstream `ConstTag` (server): `const x = init`, declared before the fragment's markup.
    pub(super) fn const_tag(&mut self, identifier: CompilerNodeIdentifier) {
        let b = self.b;
        let NodeKind::Const { declaration } = self.compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!("a const tag")
        };
        if self.schedule(identifier, declaration) {
            return;
        }
        let d = &self.javascript.get_declaration(declaration).declarations[0];
        let mut rewrite = self.rewrite();
        let mut declarator = rewrite.declarator(d);
        if let Some(init) = &mut declarator.init {
            *init = std::mem::replace(init, b.null()).into_inner_expression();
        }
        let declaration = b.declaration(
            oxc_ast::ast::VariableDeclarationKind::Const,
            vec![declarator],
        );
        self.snippets.push(declaration);
    }
}
