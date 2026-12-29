//! Where a block's binding pattern ends, which upstream leaves to acorn.

use rsvelte_svelte_compile::Target;

use super::{compile, compiled};

/// From svelte 5.63.0's `compile`.
#[test]
fn a_bracket_or_a_quote_the_pattern_only_holds_does_not_end_it() {
    for pattern in [
        "{ a = /[}]/ }",
        "{ a = /'/ }",
        r"{ a = /\/\// }",
        "{ a = /[/*]/ }",
        r"[a = /[\]]/g]",
        "{ a = `${`}`}` }",
        "{ a = '}' }",
        "{ a /* } ' */ }",
        "{ a // }\n }",
        "{ a // }\u{2028} }",
    ] {
        let blocks = [
            format!("{{#each [] as {pattern}, i (i)}}{{a}}{{/each}}"),
            format!("{{#await p then {pattern}}}{{a}}{{/await}}"),
            format!("{{#await p}}{{:catch {pattern}}}{{a}}{{/await}}"),
            format!("{{#if p}}{{@const {pattern} = p}}{{a}}{{/if}}"),
        ];
        for block in blocks {
            for script in ["<script>", "<script lang=\"ts\">"] {
                let source = format!("{script}let {{ p }} = $props();</script>{block}");
                compiled(&source, Target::Client);
            }
        }
    }
}

/// From svelte 5.63.0's `compile`.
#[test]
fn a_bracket_in_a_string_or_a_comment_does_not_end_a_patterns_type() {
    for block in [
        r#"{#each [] as { a }: { a: "}" | ")" } (a)}{a}{/each}"#,
        "{#each [] as { a }: { a: /* } */ number }}{a}{/each}",
        "{#each [] as { a }: { a: `}` }, i}{a}{/each}",
        r#"{#await p then a: { b: "}" }}{a}{/await}"#,
        r#"{#if p}{@const a: { b: "}" } = p}{a}{/if}"#,
    ] {
        let source = format!("<script lang=\"ts\">let {{ p }} = $props();</script>{block}");
        compiled(&source, Target::Client);
    }
}

/// From svelte 5.63.0's `compile`.
#[test]
fn a_pattern_that_does_not_end_is_a_javascript_error() {
    for block in [
        "{#each [] as {a]}{/each}",
        "{#each [] as {a = (1}}{/each}",
        "{#each [] as {a = \"x}}{/each}",
        "{#snippet s(x = super.x)}{/snippet}",
        "{#snippet s(x = () => super.x)}{/snippet}",
    ] {
        let code = compile(block, Target::Client).expect_err(block);
        assert_eq!(code, "js_parse_error", "{block}");
    }
    let code = compile("{#each [] as {a //}}{/each}", Target::Client).expect_err("ends early");
    assert_eq!(code, "unexpected_eof");
}

/// From svelte 5.63.0's `compile`.
#[test]
fn what_follows_a_pattern_is_not_part_of_it() {
    for block in [
        "{#each [] as {a} /* c */}{/each}",
        "{#await 1 then {a} /* c */}{/await}",
        "{#snippet s(a) /* c */}{/snippet}",
        "{#each [] as {a} `}{/each}",
        "{#snippet s(a) `}{/snippet}",
    ] {
        let code = compile(block, Target::Client).expect_err(block);
        assert_eq!(code, "expected_token", "{block}");
    }
}
