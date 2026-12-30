use oxc_allocator::Allocator;
use oxc_ast::ast::{Program, Statement};
use oxc_parser::Parser;
use oxc_span::{SPAN, SourceType};
use rsvelte_typescript_compile::print::print;

use super::{Body, async_arrow};
use crate::lower::Builder;

/// The printed arrow of `source`: an expression, or the statements of a block.
fn arrow(source: &str) -> String {
    let allocator = Allocator::default();
    let b = Builder::new(&allocator);
    let parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    assert!(parsed.diagnostics.is_empty(), "{source}");
    let mut statements: Vec<_> = parsed.program.body.into_iter().collect();
    let body = if let [Statement::ExpressionStatement(_)] = statements.as_slice() {
        let Some(Statement::ExpressionStatement(only)) = statements.pop() else {
            unreachable!("matched above")
        };
        Body::Expression(only.unbox().expression)
    } else {
        Body::Block(statements)
    };
    let arrow = b.statement(async_arrow(&b, b.parameters([]), body));
    let program = Program::new(
        SPAN,
        SourceType::mjs(),
        "",
        [],
        None,
        [],
        b.vec([arrow]),
        &b,
    );
    let code = print(&program);
    code.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_last_await_needs_no_context() {
    assert_eq!(arrow("await load(a)"), "() => load(a);");
    assert_eq!(arrow("x = await load(a)"), "async () => x = await load(a);");
}

#[test]
fn an_await_before_code_that_may_read_the_context_restores_it() {
    let restored = arrow("(await a).b");
    assert_eq!(
        restored,
        "async () => { try { return (await $.save(a))().b; } finally { $.unsave(); } };"
    );
}

#[test]
fn an_await_in_a_nested_function_is_its_own() {
    assert_eq!(
        arrow("[await a, async () => (await b).c]"),
        "async () => [await a, async () => (await b).c];"
    );
}

#[test]
fn the_computed_key_of_a_method_is_evaluated_with_the_object() {
    assert!(arrow("[{ get [await k]() { return 1; } }]").contains("$.save(k)"));
}

#[test]
fn a_loop_that_awaits_restores_the_context_for_each_value() {
    let looped = arrow("for await (const x of xs) use(x); done();");
    assert!(
        looped.contains("$.for_await(xs, $$restore, $.unsave)"),
        "{looped}"
    );
    assert!(
        looped.contains("const $$restore = $.save_context();"),
        "{looped}"
    );
}
