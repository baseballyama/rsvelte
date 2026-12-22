use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{BindingPattern, PropertyKey};
use oxc_ast_visit::VisitMut;
use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};
use rsvelte_typescript_tree::DeclarationIdentifier;

use super::{ClientCompilationContext, Lists};
use crate::lower::builder::Runtime;
use crate::lower::paths::bound_names;
use crate::lower::script::{self, Read};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `DeclarationTag` (client): declared with the fragment's `{@const}`s.
    pub(super) fn declaration_tag(
        &self,
        declaration: DeclarationIdentifier,
    ) -> Vec<oxc_ast::ast::Statement<'o>> {
        let declaration = self.javascript.get_declaration(declaration);
        script::lower_declaration_tag(&mut self.rewriter(), declaration, &self.names)
    }

    /// Upstream `ConstTag` (client): `const x = $.derived(() => init)`, read through `$.get`. A
    /// destructured tag keeps its names in one derived object, `computed_const`.
    pub(super) fn const_tag(&mut self, identifier: CompilerNodeIdentifier, l: &mut Lists<'o>) {
        let b = self.b;
        let NodeKind::Const { declaration } = self.compiler_syntax_tree.node(identifier).kind
        else {
            unreachable!("a const tag")
        };
        let d = &self.javascript.get_declaration(declaration).declarations[0];
        let init = d.init.as_ref().expect("a `{@const}` has an initializer");
        if let BindingPattern::BindingIdentifier(id) = &d.id {
            let value = self.rewrite(init.get_inner_expression());
            let derived = self.tag_const(b.runtime("derived", [b.thunk(value)]), &id.name);
            l.consts.push(b.const_at(&id.name, id.span, derived));
            self.read_const(&id.name, l);
            self.reads.insert(id.symbol_id(), Read::Get);
            return;
        }
        let mut names = Vec::new();
        bound_names(&d.id, false, &mut |binding, _| names.push(binding));
        // Inside the derived the names are plain variables.
        for binding in &names {
            self.reads.insert(binding.symbol_id(), Read::Plain);
        }
        let value = self.rewrite(init.get_inner_expression());
        let body = if is_simple_object_pattern(&d.id) {
            vec![b.return_(Some(value))]
        } else {
            let mut pattern = d.id.clone_in_with_semantic_ids(b.allocator());
            self.rewriter().visit_binding_pattern(&mut pattern);
            let object = b.object(
                names
                    .iter()
                    .map(|n| b.init(&n.name, b.id_at(&n.name, n.span))),
            );
            vec![
                b.declaration(
                    oxc_ast::ast::VariableDeclarationKind::Const,
                    [b.declarator(pattern, Some(value))],
                ),
                b.return_(Some(object)),
            ]
        };
        let object = self.names.generate("computed_const");
        let derived = b.runtime("derived", [b.arrow_block(b.parameters([]), body, false)]);
        let derived = self.tag_const(derived, "[@const]");
        l.consts.push(b.const_(&object, derived));
        self.read_const(&object, l);
        for binding in names {
            self.reads
                .insert(binding.symbol_id(), Read::Field(object.as_str().into()));
        }
    }
}

impl<'o> ClientCompilationContext<'_, 'o> {
    /// A development build names the derived after what the tag declares.
    fn tag_const(
        &self,
        derived: oxc_ast::ast::Expression<'o>,
        label: &str,
    ) -> oxc_ast::ast::Expression<'o> {
        let b = self.b;
        if self.development.dev {
            b.runtime("tag", [derived, b.string(label)])
        } else {
            derived
        }
    }

    /// A development build computes the tag at once, so that it fails where it is declared.
    fn read_const(&self, name: &str, l: &mut Lists<'o>) {
        let b = self.b;
        if self.development.dev {
            l.consts.push(b.statement(b.runtime("get", [b.id(name)])));
        }
    }
}

/// `{ a, b }`, whose object the derived can return as it is.
fn is_simple_object_pattern(pattern: &BindingPattern<'_>) -> bool {
    let BindingPattern::ObjectPattern(object) = pattern else {
        return false;
    };
    object.rest.is_none()
        && object.properties.iter().all(|p| {
            matches!((&p.key, &p.value), (PropertyKey::StaticIdentifier(key), BindingPattern::BindingIdentifier(value)) if key.name == value.name)
        })
}
