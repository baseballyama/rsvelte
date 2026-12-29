use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

use super::first_namespace_redeclaration;

/// The text of the declaration `typescript`'s first redeclaration points at.
fn redeclared(typescript: &str) -> Option<String> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, typescript, SourceType::ts()).parse();
    let span = first_namespace_redeclaration(&parsed.program)?;
    Some(typescript[span.start as usize..span.end as usize].to_owned())
}

/// TypeScript's binder gives the name to the first declaration, and its emit reads a binding of the
/// body that comes first or binds anew, where the lowering reads the namespace's property.
#[test]
fn a_binding_of_the_body_the_emit_reads_is_found() {
    for typescript in [
        "namespace N { let a = 2; export const { a } = o; M = a; }",
        "namespace N { export const [a] = [1]; function a() {} N.got = typeof a; }",
        "namespace N { let a = 2; export const a = 1; M = a; }",
        "namespace N { export const a = 1; function a() {} }",
        "namespace N { class a {} export const { a } = o; }",
        "namespace N { function a() {} export const { a } = o; }",
        "global { let a = 2; export const { a } = o; }",
        "namespace O { namespace N { let a = 2; export const { a } = o; } }",
    ] {
        assert_eq!(redeclared(typescript).as_deref(), Some("a"), "{typescript}");
    }
}

/// The emit reads the namespace's property where the export comes first and only variables or
/// classes follow, and where `var`s or a namespace merge with it.
#[test]
fn a_name_read_from_the_namespace_is_not_found() {
    for typescript in [
        "namespace N { export const { a } = o; let a = 2; }",
        "namespace N { var a = 2; export var { a } = o; }",
        "namespace N { export var { a } = o; var a; }",
        "namespace N { export function a() {} export const { a } = o; }",
        "namespace N { export function a() {} namespace a { export const x = 1; } }",
        "namespace N { let a = 2; let b = a; }",
        "namespace N { function a(): void; export const { a } = o; }",
        "declare namespace N { let a: number; export const { a }: any; }",
        "declare global { let a: number; export const { a }: any; }",
        "namespace N { let a = 2; export type a = number; }",
    ] {
        assert_eq!(redeclared(typescript), None, "{typescript}");
    }
}
