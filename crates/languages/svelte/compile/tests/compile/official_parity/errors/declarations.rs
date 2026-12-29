//! Upstream's `declaration_duplicate` for the template's declarations and the instance's imports.

use super::directives::assert_outcomes;

#[test]
fn a_name_declared_again_in_its_scope_is_a_duplicate() {
    assert_outcomes(&[
        (
            "{#each items as it}{#if x}{@const it = 1}{/if}{/each}",
            None,
        ),
        (
            "<script>let foo = 1;</script>{#if x}{let foo = 2}{/if}",
            None,
        ),
        (
            concat!(
                "<script module lang=\"ts\">class Foo {}</script><script lang=\"ts\">",
                "import type { Foo } from \"./t\"; import { type Bar } from \"./t\";</script>",
            ),
            None,
        ),
        (
            "{#each items as it}{@const it = 1}x{/each}",
            Some(("declaration_duplicate", (27, 29))),
        ),
        // Upstream declares the index in the context's scope, and reports it without a position.
        (
            "{#each items as x, x}{/each}",
            Some(("declaration_duplicate", (19, 20))),
        ),
        (
            "{#each items as {a, b}, a}{/each}",
            Some(("declaration_duplicate", (24, 25))),
        ),
        (
            "{#each items as x, i}{#each items as y, i}{/each}{/each}",
            None,
        ),
        (
            "{#each items as item}{@const a = item}{@const a = item}{/each}",
            Some(("declaration_duplicate", (46, 47))),
        ),
        (
            "<script>let foo = 1;</script>{let foo = 2}",
            Some(("declaration_duplicate", (34, 37))),
        ),
        (
            "{#snippet row(item)}{@const item = 1}{item}{/snippet}",
            Some(("declaration_duplicate", (28, 32))),
        ),
        // Upstream declares the value after it walks the branch, so the value is the duplicate.
        (
            "{#await p then v}{@const v = 1}{v}{/await}",
            Some(("declaration_duplicate", (15, 16))),
        ),
        (
            concat!(
                "<script module>import { a } from \"./a\";</script>",
                "<script>import { a } from \"./a\";</script>{a}",
            ),
            Some(("declaration_duplicate", (65, 66))),
        ),
    ]);
}

const CHILD: &str = "<script>import Child from \"./C.svelte\"; function act() {}</script>";

#[test]
fn a_fragment_takes_attributes_and_let_directives_only() {
    let cases = [
        (
            "<Child><svelte:fragment slot=\"s\" foo=\"x\" let:a>{a}</svelte:fragment></Child>",
            None,
        ),
        (
            "<Child><svelte:fragment slot=\"s\" use:act></svelte:fragment></Child>",
            Some(("svelte_fragment_invalid_attribute", (99, 106))),
        ),
        (
            "<Child><svelte:fragment slot=\"s\" {...o}></svelte:fragment></Child>",
            Some(("svelte_fragment_invalid_attribute", (99, 105))),
        ),
        (
            "<Child let:value>{#snippet children()}{value}{/snippet}</Child>",
            Some(("let_directive_snippet_conflict", (73, 82))),
        ),
        // An empty slot name is no slot.
        (
            "<Child slot=\"\" let:value>{#snippet children()}{value}{/snippet}</Child>",
            Some(("let_directive_snippet_conflict", (81, 90))),
        ),
    ]
    .map(|(markup, expected)| (format!("{CHILD}{markup}"), expected));
    let cases: Vec<_> = cases.iter().map(|(s, e)| (s.as_str(), *e)).collect();
    assert_outcomes(&cases);
}

#[test]
fn a_name_two_let_directives_of_one_element_declare_is_a_duplicate() {
    // What svelte 5.59.1 gives: a shorthand is named by the whole directive.
    assert_outcomes(&[
        ("<C let:a={x} let:b={y}></C>", None),
        (
            "<C let:a={x} let:b={x}></C>",
            Some(("declaration_duplicate", (20, 21))),
        ),
        (
            "<C let:a={{ x }} let:b={[x]}></C>",
            Some(("declaration_duplicate", (25, 26))),
        ),
        (
            "<C let:a let:a></C>",
            Some(("declaration_duplicate", (9, 14))),
        ),
    ]);
}

/// From svelte 5.63.0's `compile`.
#[test]
fn a_snippet_and_a_declaration_share_the_names_of_their_fragment() {
    assert_outcomes(&[
        (
            "{#if a}{let s = 1}{#snippet s()}{/snippet}{/if}",
            Some(("declaration_duplicate", (28, 29))),
        ),
        (
            "{let s = 1}{#snippet s()}{/snippet}",
            Some(("declaration_duplicate", (21, 22))),
        ),
        (
            "{#if a}{#snippet s()}{/snippet}{let s = 1}{/if}",
            Some(("declaration_duplicate", (36, 37))),
        ),
        (
            "{#if a}{#each b as c}{let s = 1}{/each}{#snippet s()}{/snippet}{/if}",
            None,
        ),
        // Upstream declares the value after it walks the branch.
        (
            "{#await p then v}{let v = 1}{let v = 2}{/await}",
            Some(("declaration_duplicate", (33, 34))),
        ),
    ]);
}

/// From svelte 5.63.0's `compile`.
#[test]
fn a_function_declared_again_in_a_functions_body_is_a_duplicate() {
    assert_outcomes(&[
        (
            "<script>function f() { function g() {} function g() {} }</script>",
            Some(("declaration_duplicate", (48, 49))),
        ),
        ("<script>function f(g) { function g() {} }</script>", None),
        (
            "<script>function f() { function g() {} var g; function g() {} }</script>",
            None,
        ),
        (
            concat!(
                "<script lang=\"ts\">function f() { function g(): void; ",
                "function g(a?: number) {} }</script>",
            ),
            None,
        ),
        (
            "<p onclick={function () { function a() {} function a() {} }}></p>",
            Some(("declaration_duplicate", (51, 52))),
        ),
    ]);
}

/// From svelte 5.63.0's `compile`: an import is the module's name, a type is none, and the content
/// of an element that is no component has a scope inside the one of its `let:` names.
#[test]
fn a_name_of_another_scope_or_of_a_type_is_no_duplicate() {
    assert_outcomes(&[
        ("<script>import a from \"x\";</script>{let a = 2}", None),
        ("<script module>const a = 1;</script>{let a = 2}", None),
        (
            "<script lang=\"ts\">interface a {}</script>{let a = 2}",
            None,
        ),
        (
            "<script>function a() {}</script>{let a = 2}",
            Some(("declaration_duplicate", (37, 38))),
        ),
        ("<C><p slot=\"x\" let:a>{let a = 1}</p></C>", None),
        (
            "<C><p slot=\"x\" let:a>{#snippet a()}{/snippet}</p></C>",
            None,
        ),
        (
            "<C let:a>{let a = 1}</C>",
            Some(("declaration_duplicate", (14, 15))),
        ),
        (
            concat!(
                "<script module lang=\"ts\">import type { a } from \"x\";</script>",
                "<script lang=\"ts\">let a = 1;</script>",
            ),
            None,
        ),
        (
            concat!(
                "<script module lang=\"ts\">import { a } from \"x\";</script>",
                "<script lang=\"ts\">declare const a: 1;</script>",
            ),
            None,
        ),
        (
            concat!(
                "<script module lang=\"ts\">type a = 1;</script>",
                "<script lang=\"ts\">import { a } from \"x\";</script>",
            ),
            None,
        ),
        (
            "<script module>var a = 1;</script><script>import { a } from \"x\";</script>",
            None,
        ),
    ]);
}
