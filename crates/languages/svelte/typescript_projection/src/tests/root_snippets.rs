//! Which root snippets move to the module script: those that read nothing of the instance
//! script, as svelte2tsx hoists them.

use super::project;

#[test]
fn a_root_snippet_can_read_a_module_value_without_an_instance_script() {
    let source = r#"<script lang="ts" module>
        const greeting = 'Hello';
        const meta = { render: template };
    </script>
    {#snippet template(name: string)}<p>{greeting} {name}</p>{/snippet}"#;
    let (_, output) = project(source);
    let out = &output.out;
    let (module, _) = out
        .split_once("function $$render")
        .expect("render function");
    assert!(module.contains("const template ="), "{out}");
}

#[test]
fn a_root_snippet_can_use_a_module_type_without_an_instance_script() {
    let source = r#"<script lang="ts" module>
        type Args = { name: string };
        const meta = { render: template };
    </script>
    {#snippet template(args: Args)}<p>Hello {args.name}</p>{/snippet}"#;
    let (_, output) = project(source);
    let out = &output.out;
    let (module, _) = out
        .split_once("function $$render")
        .expect("render function");
    assert!(module.contains("const template ="), "{out}");
}

#[test]
fn only_root_snippets_independent_of_the_instance_move_to_the_module() {
    let source = r#"<script lang="ts" module>
        type Args = { name: string };
        const greeting = 'Hello';
    </script>
    <script lang="ts">let local = 'Hi';</script>
    {#snippet template(args: Args)}{greeting} {args.name}{/snippet}
    {#snippet caller()}{@render child()}{/snippet}
    {#snippet child()}{local}{/snippet}"#;
    let (_, output) = project(source);
    let out = &output.out;
    let (module, render) = out
        .split_once("function $$render")
        .expect("render function");
    assert!(module.contains("const template ="), "{out}");
    assert!(render.contains("const caller ="), "{out}");
    assert!(render.contains("const child ="), "{out}");
}
