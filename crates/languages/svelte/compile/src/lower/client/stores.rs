use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{BindingPattern, Statement, VariableDeclarationKind};
use oxc_span::SPAN;

use super::ClientCompilationContext;
use crate::lower::builder::Runtime;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream's store setup: `const $name = () => $.store_get(name, '$name', $$stores)` for
    /// each subscription, then `const [$$stores, $$cleanup] = $.setup_stores()`.
    pub(super) fn store_setup(&self) -> Vec<Statement<'o>> {
        let b = self.b;
        if self.stores.is_empty() {
            return Vec::new();
        }
        let rewrite = self.rewriter();
        let mut setup: Vec<_> = (self.stores.iter())
            .map(|name| {
                let store = rewrite.store_of(name);
                let validate = self.development.dev.then(|| {
                    let store = store.clone_in(b.allocator());
                    b.runtime("validate_store", [store, b.string(&name[1..])])
                });
                let get = b.runtime("store_get", [store, b.string(name), b.id("$$stores")]);
                let get = match validate {
                    Some(validate) => b.sequence([validate, get]),
                    None => get,
                };
                b.const_(name, b.thunk(get))
            })
            .collect();
        let pattern = BindingPattern::new_array_pattern(
            SPAN,
            b.vec([b.binding("$$stores").into(), b.binding("$$cleanup").into()]),
            None::<oxc_allocator::Box<'o, oxc_ast::ast::BindingRestElement<'o>>>,
            b,
        );
        let declarator = b.declarator(pattern, Some(b.runtime("setup_stores", [])));
        setup.push(b.declaration(VariableDeclarationKind::Const, vec![declarator]));
        setup
    }
}
