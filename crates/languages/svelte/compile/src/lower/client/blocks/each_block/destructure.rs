use oxc_ast::ast::{BindingPattern, Statement};
use oxc_semantic::SymbolId;

use crate::lower::builder::Runtime;
use crate::lower::client::ClientCompilationContext;
use crate::lower::client::snippets::Hooks;
use crate::lower::paths::{Paths, bound_names};
use crate::lower::script::Read;

/// The names a destructuring context binds, and whether a default value applies to each.
pub(super) fn names(pattern: &BindingPattern<'_>) -> Vec<(SymbolId, bool)> {
    let mut names = Vec::new();
    bound_names(pattern, false, &mut |binding, default| {
        names.push((binding.symbol_id.get().expect("a bound name"), default));
    });
    names
}

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Declares the names `pattern` binds from the item.
    pub(super) fn destructure(
        &mut self,
        pattern: &'o BindingPattern<'o>,
        reactive: bool,
        declarations: &mut Vec<Statement<'o>>,
    ) {
        let b = self.b;
        for (symbol, _) in names(pattern) {
            self.reads.insert(symbol, Read::Plain);
        }
        let item = b.id("$$item");
        let item = if reactive {
            b.runtime("get", [item])
        } else {
            item
        };
        let hooks = Hooks {
            context: self,
            declarations,
        };
        Paths::new(b, hooks).extract(pattern, item);
    }
}
