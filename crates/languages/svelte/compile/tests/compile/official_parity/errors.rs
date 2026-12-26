//! The official compiler's diagnostics, and the refusals that stand where it would compile.

use rsvelte_svelte_compile::Target;

use super::{compile, compile_at};

mod awaits;
mod declarations;
mod directives;
mod options;
mod snippets;

#[test]
fn a_directive_a_component_never_takes_raises_upstreams_error() {
    for attribute in [
        "class:x",
        "use:f",
        "transition:f",
        "animate:f",
        "style:color=\"red\"",
    ] {
        let source = format!(
            "<script>import C from './C.svelte'; function f() {{}}</script><C {attribute} />"
        );
        for target in [Target::Client, Target::Server] {
            assert_eq!(
                compile(&source, target),
                Err("component_invalid_directive".to_owned()),
                "{source} on {target:?}"
            );
        }
    }
}

#[test]
fn template_errors_come_from_the_template_on_both_targets() {
    let script = "<script>import A from './A.svelte'; let v = $state(1); let el;</script>";
    for (markup, expected) in [
        ("<A x={1} x={2} />", Some("attribute_duplicate")),
        (
            "<A value={1} bind:value={v} />",
            Some("attribute_duplicate"),
        ),
        ("<div x={1} x={2}></div>", Some("attribute_duplicate")),
        ("<div class:a class:a></div>", Some("attribute_duplicate")),
        (
            "<div style:color=\"red\" style:color=\"blue\"></div>",
            Some("attribute_duplicate"),
        ),
        ("<div class=\"a\" class:a></div>", None),
        (
            "<svelte:fragment slot=\"a\">x</svelte:fragment>",
            Some("svelte_fragment_invalid_placement"),
        ),
        (
            "<A>{#if v}<svelte:fragment slot=\"a\">x</svelte:fragment>{/if}</A>",
            Some("svelte_fragment_invalid_placement"),
        ),
        ("<button is=\"x-b\" class=\"a\">b</button>", None),
        ("<my-el a=\"1\"></my-el>", None),
        ("<div><my-el a=\"1\"></my-el></div>", None),
    ] {
        let source = format!("{script}{markup}");
        for target in [Target::Client, Target::Server] {
            let outcome = compile(&source, target).err();
            assert_eq!(outcome.as_deref(), expected, "{markup} on {target:?}");
        }
    }
}

#[test]
fn a_binding_needs_a_name_or_a_member_chain_on_both_targets() {
    let script = "<script>import C from './C.svelte'; let o = $state({}); function f() { return o; \
        }</script>";
    for (markup, expected) in [
        (
            "<input bind:value={o?.a} />",
            Some("bind_invalid_expression"),
        ),
        (
            "<input bind:value={(o?.a).b} />",
            Some("bind_invalid_expression"),
        ),
        ("<C bind:value={o?.a} />", Some("bind_invalid_expression")),
        ("<C bind:value={f()} />", Some("bind_invalid_expression")),
        ("<C bind:value={1} />", Some("bind_invalid_expression")),
        ("<input bind:value={o.a} />", None),
        ("<C bind:value={o.a} />", None),
    ] {
        let source = format!("{script}{markup}");
        for target in [Target::Client, Target::Server] {
            let outcome = compile(&source, target).err();
            assert_eq!(outcome.as_deref(), expected, "{markup} on {target:?}");
        }
    }
}

#[test]
fn a_constant_cannot_be_assigned_or_bound_whatever_declares_it() {
    let script = "<script>import C from './C.svelte'; import x from './x.js'; const s = $state(0); \
        const r = $state.raw(0); const c = 1; let n = $state(0); let items = $state([{}]);";
    for (body, expected) in [
        ("</script><C bind:value={s} />", Some("constant_binding")),
        (
            "</script><input bind:value={r} />",
            Some("constant_binding"),
        ),
        (
            "</script><input bind:value={x} />",
            Some("constant_binding"),
        ),
        (
            "function f() { s = 1; }</script>",
            Some("constant_assignment"),
        ),
        (
            "function f() { s++; }</script>",
            Some("constant_assignment"),
        ),
        (
            "function f() { [n, c] = [1, 2]; }</script>",
            Some("constant_assignment"),
        ),
        (
            "function f() { ({ a: x } = {}); }</script>",
            Some("constant_assignment"),
        ),
        (
            "</script><button onclick={() => c++}>{c}</button>",
            Some("constant_assignment"),
        ),
        (
            "</script>{#each items as item, i}<button onclick={() => i++}>{i}</button>{/each}",
            Some("constant_assignment"),
        ),
        (
            "</script>{#each items as item}<input bind:value={item} />{/each}",
            Some("each_item_invalid_assignment"),
        ),
        (
            "</script>{#each items as item}<button onclick={() => item++}>{item}</button>{/each}",
            Some("each_item_invalid_assignment"),
        ),
        (
            "function f() { n = 1; s.a = 1; }</script><input bind:value={n} />",
            None,
        ),
        // Upstream does not look into a default, so this compiles to a runtime TypeError.
        ("function f() { [c = 1] = []; }</script>", None),
        (
            "</script>{#each items as item}<input bind:value={item.a} />{/each}",
            None,
        ),
    ] {
        let source = format!("{script}{body}");
        for target in [Target::Client, Target::Server] {
            let outcome = compile(&source, target).err();
            assert_eq!(outcome.as_deref(), expected, "{body} on {target:?}");
        }
    }
}

#[test]
fn assignment_errors_come_in_document_order_after_the_binding_checks() {
    let script = "<script>import C from './C.svelte'; const s = $state(0); let n = $state(0);";
    for (body, expected) in [
        (
            "function f() { s = 1; }</script><input bind:value={s} />",
            "constant_assignment",
        ),
        (
            "</script><input bind:value={s} /><button onclick={() => s++}>x</button>",
            "constant_binding",
        ),
        (
            "</script><button onclick={() => s++}>x</button><C bind:value={s} />",
            "constant_assignment",
        ),
        ("</script><div bind:foo={s}></div>", "bind_invalid_name"),
        (
            "</script><input bind:value={s} /><C bind:value={nope} />",
            "constant_binding",
        ),
        ("</script><C bind:value={nope} />", "bind_invalid_value"),
        ("</script><input bind:value={nope} />", "bind_invalid_value"),
        (
            "</script><input bind:value={n} /><p>{$nope}</p>",
            "global_reference_invalid",
        ),
    ] {
        let source = format!("{script}{body}");
        for target in [Target::Client, Target::Server] {
            let outcome = compile(&source, target).err();
            assert_eq!(outcome.as_deref(), Some(expected), "{body} on {target:?}");
        }
    }
}

#[test]
fn a_destructured_rune_raises_upstreams_error_on_both_targets() {
    for (source, expected) in [
        (
            "<script>let { a } = $derived();</script>",
            "rune_invalid_arguments_length",
        ),
        (
            "<script>let { a } = $state({ a: 1 }); const c = 1; c = 2;</script>",
            "constant_assignment",
        ),
    ] {
        for target in [Target::Client, Target::Server] {
            let outcome = compile(source, target).err();
            assert_eq!(outcome.as_deref(), Some(expected), "{source} on {target:?}");
        }
    }
}

#[test]
fn a_reserved_or_legacy_name_raises_upstreams_error_on_both_targets() {
    for (source, code) in [
        (
            "<script>let $y = 1;</script><p>{$y}</p>",
            Some("dollar_prefix_invalid"),
        ),
        (
            "<script>let $ = 1;</script>",
            Some("dollar_binding_invalid"),
        ),
        (
            "<script>function f() { function g() { let $z; } }</script>",
            Some("dollar_prefix_invalid"),
        ),
        (
            "<script>const f = function $g() {};</script>",
            Some("dollar_prefix_invalid"),
        ),
        (
            "<script>try {} catch ($e) {}</script>",
            Some("dollar_prefix_invalid"),
        ),
        (
            "<script module>function f() { try {} catch ($e) {} }</script>",
            Some("dollar_prefix_invalid"),
        ),
        (
            "<script>import $a from './a';</script>",
            Some("dollar_prefix_invalid"),
        ),
        ("<p>{$$props.x}</p>", Some("legacy_props_invalid")),
        ("<p>{$$restProps.x}</p>", Some("legacy_rest_props_invalid")),
        // A name the scope does not check waits for the analysis walk, after `$$props`.
        (
            "<script>function f() { let $z; }</script><p>{$$props.x}</p>",
            Some("legacy_props_invalid"),
        ),
        (
            "<script>function f() { try {} catch ($e) {} }</script>",
            None,
        ),
        ("<script>const c = class $C {};</script>", None),
        (
            "<script lang=\"ts\">import { type $T } from './a';</script>",
            None,
        ),
        ("<script>const f = ($p) => $p;</script>", None),
        ("{#each [1] as $x}{$x}{/each}", None),
        // The name of a function expression is at the depth of the function around it.
        (
            "<script>function g() { const f = function $x() {}; }</script>",
            None,
        ),
        (
            "<script>function g() { class $C {} }</script>",
            Some("dollar_prefix_invalid"),
        ),
        (
            "<script lang=\"ts\">import type { $T } from './t';</script>",
            None,
        ),
        // Upstream erases a `declare`d `$a`, so `{$a}` subscribes to a store named `a`.
        (
            "<script lang=\"ts\">declare const $a: string;</script>{$a}",
            Some("global_reference_invalid"),
        ),
        (
            "<script lang=\"ts\">import { writable } from 'svelte/store'; const a = writable(1); \
                declare const $a: number;</script>{$a}",
            None,
        ),
    ] {
        for target in [Target::Client, Target::Server] {
            assert_eq!(
                compile(source, target).err().as_deref(),
                code,
                "{source} on {target:?}"
            );
        }
    }
}

/// Acorn rejects these at parse time; oxc finds them in its semantic check.
#[test]
fn a_semantic_syntax_error_fails_the_compile_on_both_targets() {
    for source in [
        "<script>let a = 1; let a = 2;</script>",
        "<script>function f(a = 1) { 'use strict'; }</script>",
    ] {
        for target in [Target::Client, Target::Server] {
            let code = compile(source, target).err();
            assert!(code.is_some(), "{source} on {target:?} compiled");
        }
    }
}

#[test]
fn a_store_subscription_raises_upstreams_error_where_upstream_does() {
    let store = "import { writable } from 'svelte/store'; const a = writable(1);";
    for (source, expected) in [
        (
            format!("<script module>{store} console.log($a);</script>"),
            Some(("store_invalid_subscription", (91, 93))),
        ),
        (
            format!("<script>{store} function f(a) {{ return $a; }}</script>"),
            Some(("store_invalid_scoped_subscription", (95, 97))),
        ),
        (
            format!("<script>{store}</script>{{#each [1] as a}}{{$a}}{{/each}}"),
            Some(("store_invalid_scoped_subscription", (97, 99))),
        ),
        (
            "<script>let x = $y;</script>".to_owned(),
            Some(("global_reference_invalid", (16, 18))),
        ),
        (
            "<p>{$}</p>".to_owned(),
            Some(("global_reference_invalid", (4, 5))),
        ),
        (
            "<p>{$$x}</p>".to_owned(),
            Some(("global_reference_invalid", (4, 7))),
        ),
        ("<p>{$Foo}</p>".to_owned(), None),
        (format!("<script>{store}</script><p>{{$a}}</p>"), None),
    ] {
        for target in [Target::Client, Target::Server] {
            assert_eq!(
                compile_at(&source, target).err(),
                expected.map(|(code, span)| (code.to_owned(), span)),
                "{source} on {target:?}"
            );
        }
    }
}

#[test]
fn a_binding_upstream_rejects_on_its_element_is_refused_on_both_targets() {
    // Upstream's code for each, where this port raises it, and `unsupported` where it does not.
    for (element, code) in [
        ("<input bind:checked={x} />", "bind_invalid_target"),
        (
            "<input type=\"radio\" bind:checked={x} />",
            "bind_invalid_target",
        ),
        (
            "<input type={t} bind:checked={x} />",
            "attribute_invalid_type",
        ),
        ("<input type bind:value={x} />", "attribute_invalid_type"),
        ("<input bind:files={x} />", "bind_invalid_target"),
        ("<div bind:value={x}></div>", "bind_invalid_target"),
        (
            "<div bind:innerHTML={x}></div>",
            "attribute_contenteditable_missing",
        ),
        (
            "<div contenteditable={t} bind:textContent={x}></div>",
            "attribute_contenteditable_dynamic",
        ),
        (
            "<select multiple={t} bind:value={x}></select>",
            "attribute_invalid_multiple",
        ),
        (
            "<select multiple={t} bind:clientWidth={x}></select>",
            "attribute_invalid_multiple",
        ),
        (
            "<select multiple=\"{t}\" bind:value={x}></select>",
            "attribute_invalid_multiple",
        ),
        ("<svg bind:offsetWidth={x}></svg>", "bind_invalid_target"),
        ("<div bind:nope={x}></div>", "bind_invalid_name"),
        (
            "{#snippet s(y)}<input type=\"radio\" bind:group={y} />{/snippet}",
            "bind_group_invalid_snippet_parameter",
        ),
    ] {
        let source = format!("<script>let x = $state(); let t = $state();</script>{element}");
        for target in [Target::Client, Target::Server] {
            assert_eq!(
                compile(&source, target),
                Err(code.to_owned()),
                "{source} on {target:?}"
            );
        }
    }
}

#[test]
fn an_each_key_is_refused_without_a_context_unless_it_is_the_index() {
    // Svelte 5.57.3's `each_key_without_as` spans; the index as its own key keys nothing.
    let typescript = "<script lang=\"ts\"></script>";
    for (template, key) in [
        ("{#each a, b (k)}x{/each}", Some((13, 14))),
        ("{#each a, b (b.x)}x{/each}", Some((13, 16))),
        ("<div>{#each a, b (k)}<p>x</p>{/each}</div>", Some((18, 19))),
        (
            "{#each a, b (k)}x{/each}{#each $state as x}{/each}",
            Some((13, 14)),
        ),
        ("{#each a, b (b)}x{/each}", None),
        ("{#each a, b ((b))}x{/each}", None),
        ("{#each a, i (i)}{i}{/each}", None),
    ] {
        for target in [Target::Client, Target::Server] {
            let error = compile_at(template, target).err();
            let expected = key.map(|span| ("each_key_without_as".to_owned(), span));
            assert_eq!(error, expected, "{template} on {target:?}");
        }
    }
    // Upstream reads the key with its types erased.
    let at = |span: (u32, u32)| (span.0 + 27, span.1 + 27);
    for (template, key) in [
        ("{#each a, b (k as number)}x{/each}", Some(at((13, 14)))),
        (
            "{#each a, b ((k as any) as number)}x{/each}",
            Some(at((14, 15))),
        ),
        ("{#each a, b (b as number)}x{/each}", None),
        ("{#each a, b (b!)}x{/each}", None),
        ("{#each a, b (b satisfies number)}x{/each}", None),
    ] {
        let source = format!("{typescript}{template}");
        for target in [Target::Client, Target::Server] {
            let error = compile_at(&source, target).err();
            let expected = key.map(|span| ("each_key_without_as".to_owned(), span));
            assert_eq!(error, expected, "{source} on {target:?}");
        }
    }
}

#[test]
fn textarea_content_beside_a_value_is_textarea_invalid_content_on_both_targets() {
    let script = "<script>let a = 1;</script>\n";
    for (markup, expected) in [
        (
            "<div><textarea value=\"x\">a</textarea></div>",
            Some((33, 65)),
        ),
        // The parser has moved this content into a second `value`.
        ("<textarea value=\"x\">{a} b</textarea>", Some((28, 64))),
        ("<textarea>{a} b</textarea>", None),
    ] {
        let source = format!("{script}{markup}");
        for target in [Target::Client, Target::Server] {
            let actual = compile_at(&source, target).err();
            let actual = actual.as_ref().map(|(code, span)| (code.as_str(), *span));
            assert_eq!(
                actual,
                expected.map(|span| ("textarea_invalid_content", span)),
                "{markup} on {target:?}"
            );
        }
    }
}

#[test]
fn a_reactive_statement_in_the_instance_raises_upstreams_error() {
    // From svelte 5.57.3, compiled with `runes: true`.
    for (script, expected) in [
        (
            "let a = 1; $: b = a;",
            Some(("legacy_reactive_statement_invalid", (19, 28))),
        ),
        ("function f() { $: x; }", None),
        ("x: for (;;) break x;", None),
    ] {
        let source = format!("<script>{script}</script>");
        for target in [Target::Client, Target::Server] {
            let outcome = compile_at(&source, target).err();
            let expected = expected.map(|(code, at)| (code.to_owned(), at));
            assert_eq!(outcome, expected, "{source} on {target:?}");
        }
    }
    let module = "<script module>let a = 1; $: b = a;</script>";
    assert_eq!(compile(module, Target::Client).err(), None);
}

#[test]
fn a_typescript_feature_is_refused_before_the_template_is_analyzed() {
    assert_eq!(
        compile_at(
            "<script lang=\"ts\">enum E { A }</script>\n<svelte:window bind:foo={x} />",
            Target::Client
        )
        .err(),
        Some(("typescript_invalid_feature".to_owned(), (18, 30)))
    );
}

#[test]
fn an_accessor_field_is_refused_in_a_component_even_when_ambient() {
    // Svelte 5.63.0 refuses each as a TypeScript feature; acorn-typescript reads an ambient
    // field's initializer when the field is `readonly` without a type.
    for member in [
        "declare accessor x: number;",
        "accessor declare x: number;",
        "declare accessor readonly x = 1;",
        "accessor readonly declare x = 1;",
    ] {
        for script in ["<script lang=\"ts\">", "<script module lang=\"ts\">"] {
            let source = format!("{script}abstract class C {{ {member} }}</script>");
            assert_eq!(
                compile(&source, Target::Client),
                Err("typescript_invalid_feature".to_owned()),
                "{source}"
            );
        }
    }
}

#[test]
fn an_unknown_bind_target_under_a_cast_points_at_the_name() {
    assert_eq!(
        compile_at(
            "<script lang=\"ts\"></script><input bind:value={value as string} />",
            Target::Client
        )
        .err(),
        Some(("bind_invalid_value".to_owned(), (46, 51)))
    );
}

#[test]
fn a_default_export_is_refused_before_the_typescript_it_holds() {
    assert_eq!(
        compile_at(
            "<script lang=\"ts\">export default class { @dec m() {} };</script>",
            Target::Client
        )
        .err(),
        Some(("module_illegal_default_export".to_owned(), (18, 54)))
    );
}

#[test]
fn a_decorated_default_export_takes_the_semicolon_after_it() {
    for (source, end) in [
        (
            "<script lang=\"ts\">export default @dec class {};</script>",
            47,
        ),
        (
            "<script lang=\"ts\">export default @dec class {} ;</script>",
            48,
        ),
        (
            "<script lang=\"ts\">export default @dec class {}</script>",
            46,
        ),
    ] {
        assert_eq!(
            compile_at(source, Target::Client).err(),
            Some(("module_illegal_default_export".to_owned(), (18, end))),
            "{source}"
        );
    }
}

#[test]
fn a_decorator_or_an_accessor_field_in_a_plain_script_stops_where_acorn_stops() {
    // acorn stops at a decorator's `@`, and reads `accessor` as a field name and stops after it.
    for (source, at) in [
        ("<script>class C { @dec m() {} }</script>", "@dec"),
        ("<script>class C { accessor a = 1; }</script>", "a = 1"),
        (
            "<script>class C { static accessor #a = 1; }</script>",
            "#a = 1",
        ),
    ] {
        let at = source.find(at).expect("stop") as u32;
        for target in [Target::Client, Target::Server] {
            assert_eq!(
                compile_at(source, target).map(|_| ()),
                Err(("js_parse_error".to_owned(), (at, at))),
                "{source} on {target:?}"
            );
        }
    }
}

#[test]
fn an_unbound_bind_target_is_reported_without_its_type_cast() {
    // From svelte 5.57.3.
    for (markup, span) in [
        ("<input bind:value={value as string} />", (46, 51)),
        ("<input bind:value={(value)} />", (47, 52)),
        ("<input bind:value={value!} />", (46, 51)),
    ] {
        let source = format!("<script lang=\"ts\"></script>{markup}");
        for target in [Target::Client, Target::Server] {
            let error = compile_at(&source, target).err();
            assert_eq!(
                error,
                Some(("bind_invalid_value".to_owned(), span)),
                "{source} on {target:?}"
            );
        }
    }
}
