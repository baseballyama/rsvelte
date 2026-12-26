//! `{@const}` errors upstream raises only in another mode, where the code it emits without them
//! throws.

use rsvelte_svelte_compile::Target;

use super::compile_at;

#[test]
fn const_tag_errors_are_raised_where_upstream_raises_them() {
    let component = "<script>import C from './C.svelte';</script>";
    let content = |inside: &str| format!("{component}<C>{{@const foo = 1}}{inside}</C>");
    for (source, expected) in [
        // Upstream checks this outside runes mode.
        (
            "<script>let x = 1;</script>{#if x}{@const a = b}{@const b = c}{@const c = b}{a}{/if}"
                .to_owned(),
            Some(("const_tag_cycle", (34, 48))),
        ),
        (
            "<script>let x = 1;</script>{#if x}{@const a = 1}{@const b = a}{b}{/if}".to_owned(),
            None,
        ),
        // And this with `experimental.async`, where the code it emits without it throws: a
        // snippet directly in a component is a prop, declared outside the content, so neither it
        // nor a snippet in it reads the content's `{@const}`s.
        (
            content("{#snippet s()}<p>{foo}</p>{/snippet}"),
            Some(("const_tag_invalid_reference", (81, 84))),
        ),
        (
            content("{#snippet s()}<div>{#snippet t()}{foo}{/snippet}</div>{/snippet}"),
            Some(("const_tag_invalid_reference", (97, 100))),
        ),
        // Upstream does not check these in either mode, and the code it emits throws too.
        (
            content("{#snippet s()}<C>{#snippet s()}{foo}{/snippet}</C>{/snippet}"),
            Some(("const_tag_invalid_reference", (95, 98))),
        ),
        (
            content(concat!(
                "{#snippet s()}<svelte:boundary>{#snippet failed()}{foo}{/snippet}",
                "</svelte:boundary>{/snippet}"
            )),
            Some(("const_tag_invalid_reference", (114, 117))),
        ),
        // A snippet anywhere else stays inside the content and reads them.
        (content("<div>{#snippet s()}{foo}{/snippet}</div>"), None),
        (
            format!(
                "{component}<C>{{const foo = 1}}<div>{{#snippet s()}}{{foo}}{{/snippet}}</div></C>"
            ),
            None,
        ),
        (content("{#if foo}{#snippet s()}{foo}{/snippet}{/if}"), None),
        (content("<C>{#snippet s()}{foo}{/snippet}</C>"), None),
        // Nor does it check a boundary's `failed` without `experimental.async`.
        (
            "<svelte:boundary>{@const foo = 1}{#snippet failed()}{foo}{/snippet}</svelte:boundary>"
                .to_owned(),
            None,
        ),
    ] {
        for target in [Target::Client, Target::Server] {
            let actual = compile_at(&source, target).err();
            let actual = actual.as_ref().map(|(code, span)| (code.as_str(), *span));
            match expected {
                Some(expected) => assert_eq!(actual, Some(expected), "{source} on {target:?}"),
                None => assert!(
                    !actual.is_some_and(|(code, _)| code.starts_with("const_tag")),
                    "{source} on {target:?}: {actual:?}"
                ),
            }
        }
    }
}
