//! A `static` that ends its line in a TypeScript class: the compiler reads it as acorn-typescript
//! does, as a field named `static`, and lint and the editor as typescript-eslint does, as a
//! modifier of the member on the next line.

use oxc_ast::ast::{ClassElement, Statement};
use rsvelte_svelte_syntax::parse::{parse, parse_as_svelte_eslint_parser, parse_for_editor};
use rsvelte_svelte_syntax::syntax_tree::Component;

const SOURCE: &str = "<script lang=\"ts\">\nclass C {\nstatic\nx = 1\n}\n</script>\n";

/// Each member of the class, as its name, whether it is static, and its text.
fn members(component: &Component) -> Vec<(String, bool, &str)> {
    let instance = component.instance.as_ref().expect("the script");
    let program = component.javascript.get_program(instance.program);
    let Some(Statement::ClassDeclaration(class)) = program.body.first() else {
        panic!("the class");
    };
    (class.body.body.iter())
        .map(|element| {
            let ClassElement::PropertyDefinition(field) = element else {
                panic!("a field");
            };
            let name = field
                .key
                .static_name()
                .expect("a name")
                .display()
                .to_string();
            let span = field.span;
            (
                name,
                field.r#static,
                &SOURCE[span.start as usize..span.end as usize],
            )
        })
        .collect()
}

#[test]
fn the_compiler_reads_a_field_named_static() {
    let component = parse(SOURCE).expect("acorn-typescript reads it");
    assert_eq!(
        members(&component),
        [
            ("static".to_owned(), false, "static"),
            ("x".to_owned(), false, "x = 1")
        ]
    );
}

#[test]
fn lint_and_the_editor_read_a_static_field() {
    for component in [
        parse_as_svelte_eslint_parser(SOURCE).expect("typescript-eslint reads it"),
        parse_for_editor(SOURCE).expect("the editor reads it"),
    ] {
        assert_eq!(
            members(&component),
            [("x".to_owned(), true, "static\nx = 1")]
        );
    }
}
