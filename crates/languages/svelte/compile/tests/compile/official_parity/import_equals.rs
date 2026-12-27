//! TypeScript's module syntax at the top level, which svelte 5.57.3 and 5.59.1 print into output
//! that does not parse: an import equals or an export assignment is refused, and a namespace export
//! erased, on purpose (`DIVERGENCES.md#typescript-module-syntax`). Inside a namespace both refuse
//! the namespace, which `namespaces.rs` pins.

use rsvelte_svelte_compile::Target;

use super::outcomes::{Outcome, assert_component_outcomes};

const IMPORT_EQUALS: &str = "`import name = …` is not supported yet";
const EXPORT_ASSIGNMENT: &str = "`export = …` is not supported yet";

#[test]
fn typescript_module_syntax_is_refused_where_svelte_prints_it_as_typescript() {
    let cases: &[(&str, Outcome<'_>)] = &[
        (
            "<script lang=\"ts\">import A = B.C;</script>",
            Some(("unsupported", IMPORT_EQUALS, 18)),
        ),
        (
            "<script lang=\"ts\">export import A = B.C;</script>",
            Some(("unsupported", IMPORT_EQUALS, 25)),
        ),
        (
            "<script lang=\"ts\">import A = require(\"x\");</script>",
            Some(("unsupported", IMPORT_EQUALS, 18)),
        ),
        (
            "<script lang=\"ts\">import type A = require(\"x\");</script>",
            Some(("unsupported", IMPORT_EQUALS, 18)),
        ),
        (
            "<script lang=\"ts\">export = foo;</script>",
            Some(("unsupported", EXPORT_ASSIGNMENT, 18)),
        ),
        (
            "<script lang=\"ts\">const foo = 1; export = foo;</script>",
            Some(("unsupported", EXPORT_ASSIGNMENT, 33)),
        ),
    ];
    assert_component_outcomes(cases);
}

#[test]
fn a_module_script_s_export_of_an_import_alias_is_undefined() {
    // Svelte 5.63.0's scopes do not read an import alias, so it finds no `A` before the refusal.
    let cases: &[(&str, Outcome<'_>)] = &[
        (
            "<script module lang=\"ts\">import A = B.C; export { A };</script>",
            Some(("export_undefined", "`A` is not defined", 50)),
        ),
        (
            "<script module lang=\"ts\">export import A = B.C; export { A };</script>",
            Some(("export_undefined", "`A` is not defined", 57)),
        ),
        (
            "<script module lang=\"ts\">import A = require(\"x\"); export { A as Z };</script>",
            Some(("export_undefined", "`A` is not defined", 59)),
        ),
    ];
    assert_component_outcomes(cases);
}

#[test]
fn a_module_script_s_type_export_looks_up_no_value() {
    // Svelte 5.63.0 compiles each, and rsvelte refuses only the alias.
    for (script, code) in [
        ("export type { Q };", None),
        ("import A = B.C; export type { A };", Some("unsupported")),
        ("import A = B.C; export { type A };", Some("unsupported")),
        (
            "import A = B.C; export type { A as Z };",
            Some("unsupported"),
        ),
        (
            "import A = require(\"x\"); export type { A };",
            Some("unsupported"),
        ),
    ] {
        let source = format!("<script module lang=\"ts\">{script}</script>");
        let raised = super::compile(&source, Target::Client).err();
        assert_eq!(raised.as_deref(), code, "{source}");
    }
}

#[test]
fn a_namespace_export_is_erased_where_svelte_prints_it() {
    for script in [
        "export as namespace N;",
        "let a = 1; export as namespace N;",
    ] {
        let source = format!("<script lang=\"ts\">{script}</script>");
        for target in [Target::Client, Target::Server] {
            let output =
                super::compile(&source, target).unwrap_or_else(|code| panic!("{source}: {code}"));
            assert!(!output.contains("namespace"), "{source}: {output}");
        }
    }
}

#[test]
fn a_module_script_s_export_of_what_the_stripping_removes_is_undefined() {
    // Svelte 5.63.0 strips each declaration, then finds no `Q`; a value merged with a type stays.
    let undefined = |at| Some(("export_undefined", "`Q` is not defined", at));
    let cases: &[(&str, Outcome<'_>)] = &[
        (
            "<script module lang=\"ts\">type Q = 1; export { Q };</script>",
            undefined(46),
        ),
        (
            "<script module lang=\"ts\">interface Q {} export { Q };</script>",
            undefined(49),
        ),
        (
            "<script module lang=\"ts\">declare const Q: 1; export { Q };</script>",
            undefined(54),
        ),
        (
            "<script module lang=\"ts\">declare function Q(): void; export { Q };</script>",
            undefined(62),
        ),
        (
            "<script module lang=\"ts\">declare class Q {} export { Q };</script>",
            undefined(53),
        ),
        (
            "<script module lang=\"ts\">namespace Q {} export { Q };</script>",
            undefined(49),
        ),
        (
            "<script module lang=\"ts\">import type { Q } from \"x\"; export { Q };</script>",
            undefined(62),
        ),
        (
            "<script module lang=\"ts\">import { type Q } from \"x\"; export { Q };</script>",
            undefined(62),
        ),
        (
            "<script module lang=\"ts\">declare const Q: 1;\ninterface Q {} export { Q };</script>",
            undefined(69),
        ),
        (
            "<script module lang=\"ts\">import { Q } from \"x\"; export { Q };</script>",
            None,
        ),
        (
            "<script module lang=\"ts\">class Q {}\ninterface Q {} export { Q };</script>",
            None,
        ),
        (
            "<script module lang=\"ts\">function Q() {}\nnamespace Q {} export { Q };</script>",
            None,
        ),
        (
            "<script module lang=\"ts\">abstract class Q {} export { Q };</script>",
            None,
        ),
    ];
    assert_component_outcomes(cases);
}

#[test]
fn a_module_script_s_export_of_a_value_merged_with_an_ambient_declaration_is_defined() {
    // Svelte 5.63.0 strips the ambient declarations and keeps the value; a lone signature and a
    // namespace without a value go.
    let script = |body: &str| format!("<script module lang=\"ts\">{body}</script>");
    let undefined = |at| Some(("export_undefined", "`X` is not defined", at));
    for (body, expected) in [
        (
            "declare function X(): void;\nfunction X() {}\nexport { X };",
            None,
        ),
        (
            "function X() {}\ndeclare function X(): void;\nexport { X };",
            None,
        ),
        (
            "declare function X(): void;\nfunction X() {}\nexport { X as Y };",
            None,
        ),
        (
            "declare function X(a: number): void;\ndeclare function X(a: string): void;\n\
             function X(a: any) {}\nexport { X };",
            None,
        ),
        ("declare var X: number;\nvar X = 1;\nexport { X };", None),
        ("var X = 1;\ndeclare var X: number;\nexport { X };", None),
        ("function X(): void;\nexport { X };", undefined(54)),
        (
            "namespace X { declare const a: number; }\nexport { X };",
            undefined(75),
        ),
        (
            "namespace X { export type T = 1; }\nexport { X };",
            undefined(69),
        ),
    ] {
        assert_component_outcomes(&[(script(body).as_str(), expected)]);
    }
}
