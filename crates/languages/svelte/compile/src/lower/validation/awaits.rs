//! Acorn's errors for an `await` outside an async function, which oxc's parser leaves on the tree
//! for the compiler to raise.

use oxc_ast::ast::{
    AccessorProperty, ArrowFunctionExpression, AwaitExpression, Expression, ForOfStatement,
    Function, PropertyDefinition, TSEnumBody, TSModuleBlock, VariableDeclaration,
    VariableDeclarationKind,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::GetSpan;
use oxc_syntax::scope::ScopeFlags;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::performance::stack::grow;
use rsvelte_kernel::source::positions::Span;

use crate::input::CompileInput;

/// What an `await` stands in, as acorn reads a module.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    /// An async function, or the top level, where acorn reads an await expression.
    Async,
    /// A function that is not async, or a class field's initializer, which acorn reads as one.
    Function,
}

struct Awaits<'t> {
    /// The trees walked, which know the code acorn never reads.
    javascript: &'t rsvelte_typescript_tree::Tree,
    context: Context,
    /// Whether an enum's or a namespace's body is a function, as in TypeScript's emit acorn
    /// reads.
    lowers: bool,
    error: Option<Diagnostic>,
}

/// The first `await` acorn rejects in the scripts and the template expressions, in document order.
///
/// # Errors
///
/// Acorn's `js_parse_error` at that `await`.
pub(in crate::lower) fn check(input: &CompileInput<'_>) -> Result<(), Diagnostic> {
    let javascript = input.component.javascript;
    let mut walk = Awaits {
        javascript,
        context: Context::Async,
        lowers: javascript.erases_typescript(),
        error: None,
    };
    // The parts do not overlap, so the part that starts first holds the first error.
    let mut first: Option<(u32, Diagnostic)> = None;
    let mut found = |start: u32, walk: &mut Awaits<'_>| {
        if let Some(error) = walk.error.take()
            && first.as_ref().is_none_or(|(at, _)| start < *at)
        {
            first = Some((start, error));
        }
    };
    for p in input
        .component
        .module
        .into_iter()
        .chain(input.component.instance)
    {
        let program = javascript.get_program(p);
        walk.visit_program(program);
        found(program.span.start, &mut walk);
    }
    for (_, e) in javascript.expressions() {
        walk.visit_expression(e);
        found(e.span().start, &mut walk);
    }
    for (_, d) in javascript.declarations() {
        walk.visit_variable_declaration(d);
        found(d.span.start, &mut walk);
    }
    first.map_or(Ok(()), |(_, error)| Err(error))
}

impl Awaits<'_> {
    fn raise(&mut self, message: &str, at: u32) {
        if self.error.is_none() && !self.javascript.unread_by_acorn(at) {
            self.error = Some(crate::lower::error(
                "js_parse_error",
                message,
                Span::new(at, at),
            ));
        }
    }

    fn within(&mut self, context: Context, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.context, context);
        visit(self);
        self.context = outer;
    }
}

impl<'a> Visit<'a> for Awaits<'_> {
    fn visit_expression(&mut self, it: &Expression<'a>) {
        if self.error.is_none() {
            grow(|| walk::walk_expression(self, it));
        }
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        let context = if it.r#async {
            Context::Async
        } else {
            Context::Function
        };
        self.within(context, |w| walk::walk_function(w, it, flags));
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let context = if it.r#async {
            Context::Async
        } else {
            Context::Function
        };
        self.within(context, |w| walk::walk_arrow_function_expression(w, it));
    }

    fn visit_ts_module_block(&mut self, it: &TSModuleBlock<'a>) {
        let context = if self.lowers {
            Context::Function
        } else {
            self.context
        };
        self.within(context, |w| walk::walk_ts_module_block(w, it));
    }

    fn visit_ts_enum_body(&mut self, it: &TSEnumBody<'a>) {
        let context = if self.lowers {
            Context::Function
        } else {
            self.context
        };
        self.within(context, |w| walk::walk_ts_enum_body(w, it));
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        // The loop is the nearest place the tree knows for the `await` acorn stops at.
        if it.r#await && self.context == Context::Function {
            self.raise("Unexpected token", it.span.start);
        }
        walk::walk_for_of_statement(self, it);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        if it.kind == VariableDeclarationKind::AwaitUsing && self.context == Context::Function {
            self.raise(
                "Cannot use keyword 'await' outside an async function",
                it.span.start,
            );
        }
        walk::walk_variable_declaration(self, it);
    }

    // Acorn reads a field's initializer as the body of a method that is not async.
    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        self.visit_decorators(&it.decorators);
        self.visit_property_key(&it.key);
        if let Some(value) = &it.value {
            self.within(Context::Function, |w| w.visit_expression(value));
        }
    }

    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        self.visit_decorators(&it.decorators);
        self.visit_property_key(&it.key);
        if let Some(value) = &it.value {
            self.within(Context::Function, |w| w.visit_expression(value));
        }
    }

    fn visit_await_expression(&mut self, it: &AwaitExpression<'a>) {
        // oxc's semantic checker reports one in a static block.
        if self.context != Context::Function {
            return walk::walk_await_expression(self, it);
        }
        self.raise(
            "Cannot use keyword 'await' outside an async function",
            it.span.start,
        );
    }
}
