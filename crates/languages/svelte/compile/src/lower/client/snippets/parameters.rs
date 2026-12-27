use oxc_ast::ast::{BindingPattern, Expression, FormalParameter, Statement};
use oxc_semantic::SymbolId;
use oxc_span::GetSpan;
use rsvelte_svelte_semantic::compiler_syntax_tree::Snippet;

use crate::lower::builder::Runtime;
use crate::lower::client::ClientCompilationContext;
use crate::lower::paths::{Destructure, Path, Paths, Temporary};
use crate::lower::script::Read;

pub(super) struct Parameters<'o> {
    pub(super) arguments: Vec<FormalParameter<'o>>,
    pub(super) declarations: Vec<Statement<'o>>,
    pub(super) saved_reads: Vec<(SymbolId, Option<Read>)>,
}

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn snippet_parameters(&mut self, snippet: &Snippet) -> Parameters<'o> {
        let b = self.b;
        let parameters: &'o [FormalParameter<'o>] =
            &self.javascript.get_parameters(snippet.parameters).items;
        let mut arguments = Vec::with_capacity(parameters.len() + 1);
        arguments.push(b.parameter(b.binding("$$anchor")));
        let mut result = Parameters {
            arguments,
            declarations: Vec::new(),
            saved_reads: Vec::with_capacity(parameters.len()),
        };
        for parameter in parameters {
            self.parameter_reads(&parameter.pattern, &mut result.saved_reads);
        }
        for (index, parameter) in parameters.iter().enumerate() {
            if let (BindingPattern::BindingIdentifier(name), None) =
                (&parameter.pattern, &parameter.initializer)
            {
                self.reads.insert(name.symbol_id(), Read::Call);
                let noop = b.member(b.id("$"), "noop");
                result
                    .arguments
                    .push(b.default_parameter_at(&name.name, name.span, noop));
                continue;
            }
            let alias = format!("$$arg{index}");
            let value = b.optional_call(b.id(&alias), []);
            result.arguments.push(b.parameter(b.binding(&alias)));
            let hooks = Hooks {
                context: self,
                declarations: &mut result.declarations,
            };
            let mut paths = Paths::new(b, hooks);
            match &parameter.initializer {
                Some(fallback) => paths.extract_with_default(&parameter.pattern, fallback, value),
                None => paths.extract(&parameter.pattern, value),
            }
        }
        result
    }

    /// Reads every name a parameter binds as it is, until its path is read.
    fn parameter_reads(
        &mut self,
        pattern: &BindingPattern<'_>,
        saved: &mut Vec<(SymbolId, Option<Read>)>,
    ) {
        crate::lower::paths::bound_names(pattern, false, &mut |binding, _| {
            let symbol = binding.symbol_id();
            self.scope = self.res.scoping().symbol_scope_id(symbol);
            saved.push((symbol, self.reads.insert(symbol, Read::Plain)));
        });
    }
}

/// Upstream's `build_block_binding`: a snippet or an `{#each}` reads each name its pattern binds
/// through a thunk, or through a derived when a default applies or it is a temporary.
pub(in crate::lower::client) struct Hooks<'c, 'x, 'o> {
    pub(in crate::lower::client) context: &'c mut ClientCompilationContext<'x, 'o>,
    pub(in crate::lower::client) declarations: &'c mut Vec<Statement<'o>>,
}

impl<'o> Destructure<'o, 'o> for Hooks<'_, '_, 'o> {
    const IN_ORDER: bool = true;

    fn rewrite(&mut self, e: &'o Expression<'o>) -> Expression<'o> {
        self.context.rewrite(e)
    }

    fn parentheses(&self, e: &Expression<'_>) -> u8 {
        self.context.javascript.parentheses(e.span())
    }

    fn temporary_name(&mut self, kind: Temporary) -> String {
        self.context.names.generate(match kind {
            Temporary::Array => "$$array",
            Temporary::Object => "$$object",
        })
    }

    fn temporary(&mut self, name: &str, value: Expression<'o>) -> Expression<'o> {
        let b = self.context.b;
        let derived = b.runtime("derived_safe_equal", [b.thunk(value)]);
        self.declarations.push(b.let_(name, Some(derived)));
        b.runtime("get", [b.id(name)])
    }

    fn path(&mut self, path: Path<'o, 'o>) {
        let b = self.context.b;
        let name = &path.binding.name;
        let mut value = b.thunk(path.value);
        if path.default {
            value = b.runtime("derived_safe_equal", [value]);
        }
        (self.declarations).push(b.let_at(name, path.binding.span, Some(value)));
        // A development build reads each name at once, to throw where it is used too early.
        if self.context.development.dev {
            let read = if path.default {
                b.runtime("get", [b.id(name)])
            } else {
                b.call(b.id(name), [])
            };
            self.declarations.push(b.statement(read));
        }
        let read = if path.default { Read::Get } else { Read::Call };
        self.context.reads.insert(path.binding.symbol_id(), read);
    }
}
