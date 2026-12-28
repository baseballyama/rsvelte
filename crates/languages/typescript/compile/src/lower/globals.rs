//! A `global` block without `declare`, which TypeScript's parser reads and its emit lowers as a
//! namespace named `global`; only its checker refuses one.

use oxc_allocator::{ArenaBox, TakeIn};
use oxc_ast::ast::{
    BindingIdentifier, Statement, TSNamespaceDeclarationBody, TSNamespaceDeclarationKind,
};
use oxc_ast_visit::{VisitMut, walk_mut};

use crate::build::Builder;

pub(super) struct Globals<'a> {
    b: Builder<'a>,
}

impl<'a> Globals<'a> {
    pub(super) fn new(allocator: &'a oxc_allocator::Allocator) -> Self {
        Self {
            b: Builder::new(allocator),
        }
    }
}

impl<'a> VisitMut<'a> for Globals<'a> {
    fn visit_statement(&mut self, it: &mut Statement<'a>) {
        if matches!(it, Statement::TSGlobalDeclaration(global) if !global.declare) {
            let Statement::TSGlobalDeclaration(global) = it.take_in(&self.b) else {
                unreachable!("matched as a global block");
            };
            let global = global.unbox();
            let id = BindingIdentifier::new(global.global_span, "global", &self.b);
            let body =
                TSNamespaceDeclarationBody::TSModuleBlock(ArenaBox::new_in(global.body, &self.b));
            let kind = TSNamespaceDeclarationKind::Namespace;
            *it = Statement::new_ts_namespace_declaration(
                global.span,
                id,
                body,
                kind,
                false,
                &self.b,
            );
        }
        walk_mut::walk_statement(self, it);
    }
}
