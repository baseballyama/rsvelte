use rsvelte_svelte_syntax::parse::parse;
use rsvelte_svelte_syntax::syntax_tree::Component;

use super::Analysis;
use crate::compiler_syntax_tree::{CompilerSyntaxTree, NodeKind, lower};
use crate::input::ComponentInput;

/// Analyzes `source` as `App.svelte` and hands `f` the parsed, lowered and analyzed component.
fn analyzed<R>(source: &str, f: impl FnOnce(&Component, &CompilerSyntaxTree, &Analysis) -> R) -> R {
    let component = parse(source).expect("parses");
    let lowered = lower(&component, source);
    let res = crate::resolve_component(&component, &lowered);
    let input = ComponentInput::new(&component, &lowered, source, "App.svelte");
    f(&component, &lowered, &super::analyze(&input, &res))
}

/// Whether each argument of each `{@render}` tag in `source` has a call, in document order.
fn render_calls(source: &str) -> Vec<Vec<bool>> {
    analyzed(source, |_, lowered, analysis| {
        lowered
            .nodes
            .iter()
            .filter_map(|node| match node.kind {
                NodeKind::Render { expression } => Some(
                    analysis
                        .render_arguments(expression)
                        .iter()
                        .map(|m| m.has_call)
                        .collect(),
                ),
                _ => None,
            })
            .collect()
    })
}

#[test]
fn each_render_argument_has_its_own_metadata() {
    let source = "<script>let { f, y } = $props();</script>\n\
                  {#snippet row(a, b)}{a}{b}{/snippet}\n\
                  {@render row(f(y), y)}\n{@render row?.(y, f(y))}";
    assert_eq!(render_calls(source), [vec![true, false], vec![false, true]]);
}

#[test]
fn a_render_tag_needs_no_context_for_its_call() {
    let source = "<script>let { children, f } = $props();</script>{@render children?.()}";
    assert!(!analyzed(source, |_, _, analysis| analysis.needs_context));
    let with_call = "<script>let { children, f } = $props();</script>{@render children(f())}";
    assert!(analyzed(with_call, |_, _, analysis| analysis.needs_context));
}

#[test]
fn a_global_block_scopes_no_element_and_uses_its_rules() {
    let source = "<div class=\"tabs\"><a>x</a></div><p class=\"x\">y</p>\n\
                  <style>:global { .tabs { & > a { color: red } } } .x { color: red }</style>";
    analyzed(source, |_, lowered, analysis| {
        let scoped: Vec<&str> = lowered
            .nodes
            .iter_enumerated()
            .filter(|&(identifier, _)| analysis.scoped[identifier])
            .map(|(_, node)| {
                &source[node.span.start_offset as usize..node.span.start_offset as usize + 2]
            })
            .collect();
        assert_eq!(scoped, ["<p"]);
        assert!(analysis.stylesheet_used.iter().all(|&used| used));
    });
}

#[test]
fn a_call_in_a_snippet_default_or_a_block_pattern_needs_context() {
    let needs = |source: &str| analyzed(source, |_, _, analysis| analysis.needs_context);
    let script = "<script>let { f, xs } = $props();</script>";
    assert!(!needs(&format!(
        "{script}{{#snippet s(v = 1)}}{{v}}{{/snippet}}{{@render s()}}"
    )));
    assert!(needs(&format!(
        "{script}{{#snippet s(v = f())}}{{v}}{{/snippet}}{{@render s()}}"
    )));
    assert!(needs(&format!(
        "{script}{{#each xs as {{ v = f() }}}}{{v}}{{/each}}"
    )));
    assert!(needs(&format!(
        "{script}{{#await xs then [v = f()]}}{{v}}{{/await}}"
    )));
}

#[test]
fn a_store_subscription_is_state_and_asks_of_its_store() {
    // Each template expression's text with its metadata, and whether the component needs context.
    let metas = |source: &str| {
        analyzed(source, |component, _, analysis| {
            let mut metas: Vec<(String, bool, bool, bool)> = component
                .javascript
                .expressions()
                .filter_map(|(identifier, e)| {
                    let meta = analysis.expressions.get(&identifier)?;
                    let span = oxc_span::GetSpan::span(e);
                    let text = source[span.start as usize..span.end as usize].to_owned();
                    Some((
                        text,
                        meta.has_state,
                        meta.has_call,
                        meta.first_store_subscription.is_some(),
                    ))
                })
                .collect();
            metas.sort();
            (metas, analysis.needs_context)
        })
    };
    // Whether svelte 5.57.3 pushes a context for each, in runes mode.
    let local = "<script>const f = { subscribe: (fn) => { fn(() => 1); return () => {}; } };\
                 </script><p>{$f()}</p>";
    assert_eq!(
        metas(local),
        (vec![("$f()".to_owned(), true, true, true)], false)
    );
    // A prop's subscription is unsafe as the prop is, so calling it needs context.
    let prop = "<script>let { f } = $props();</script><p>{$f()}</p>";
    assert_eq!(
        metas(prop),
        (vec![("$f()".to_owned(), true, true, true)], true)
    );
    let prop_read = "<script>let { f } = $props();</script><p>{$f}</p>";
    assert_eq!(
        metas(prop_read),
        (vec![("$f".to_owned(), true, false, true)], false)
    );
    let import = "<script>import { writable } from 'svelte/store'; const count = writable(0);\
                  </script><p>{$count}</p>";
    assert_eq!(
        metas(import),
        (vec![("$count".to_owned(), true, false, true)], true)
    );
}

#[test]
fn no_selector_matches_an_element_inside_svelte_head() {
    // From the official compiler: `*` scopes only the `<p>`, `meta` is unused, and `.x` scopes
    // only the `<p>`, even through an `{#if}` inside the head.
    for (style, scoped, used) in [
        ("* { color: red }", &["<p"][..], true),
        ("meta { color: red }", &[][..], false),
        (".x { color: red }", &["<p"][..], true),
    ] {
        let source = format!(
            "<svelte:head><meta class=\"x\" />\
             {{#if a}}<span class=\"x\"></span>{{/if}}</svelte:head>\
             <p class=\"x\"></p><style>{style}</style>"
        );
        analyzed(&source, |_, lowered, analysis| {
            let actual: Vec<&str> = lowered
                .nodes
                .iter_enumerated()
                .filter(|&(identifier, _)| analysis.scoped[identifier])
                .map(|(_, node)| {
                    &source[node.span.start_offset as usize..node.span.start_offset as usize + 2]
                })
                .collect();
            assert_eq!(actual, scoped, "{style}");
            assert_eq!(analysis.stylesheet_used, [used], "{style}");
        });
    }
}

#[test]
fn a_custom_element_with_attributes_makes_its_parent_s_children_dynamic() {
    let dynamic = |source: &str| {
        analyzed(source, |_, lowered, analysis| {
            let (div, _) = lowered
                .nodes
                .iter_enumerated()
                .find(|(_, node)| {
                    matches!(&node.kind, NodeKind::Element(el) if el.name.text(source) == "div")
                })
                .expect("a div");
            analysis.dynamic[div]
        })
    };
    assert!(dynamic(
        "<div><custom-elements with=\"attributes\"></custom-elements></div>"
    ));
    assert!(dynamic("<div><p is=\"x-y\" title=\"t\"></p></div>"));
    assert!(!dynamic("<div><custom-elements></custom-elements></div>"));
    // A scoped one gets upstream's empty `class` (runtime-runes custom-element-svelte-class).
    assert!(dynamic(
        "<div><my-element></my-element></div><style>my-element { color: red; }</style>"
    ));
    assert!(!dynamic(
        "<div><my-element></my-element></div><style>p { color: red; }</style>"
    ));
    assert!(!dynamic("<div><p title=\"t\"></p></div>"));
}

#[test]
fn a_rune_call_around_state_is_a_call_as_any_other() {
    let source = "<script>let s = $state([1]);</script>\
                  <p>{2 in $state.snapshot(s)}</p><p>{$state.snapshot(1)}</p>";
    let mut calls: Vec<(String, bool)> = analyzed(source, |component, _, analysis| {
        component
            .javascript
            .expressions()
            .filter_map(|(identifier, e)| {
                let meta = analysis.expressions.get(&identifier)?;
                let text = oxc_span::GetSpan::span(e).source_text(source).to_owned();
                Some((text, meta.has_call))
            })
            .collect()
    });
    calls.sort();
    // Upstream's CallExpression visitor: the rune's callee is pure, and only the first reads state.
    assert_eq!(
        calls,
        [
            ("$state.snapshot(1)".to_owned(), false),
            ("2 in $state.snapshot(s)".to_owned(), true),
        ]
    );
}

#[test]
fn a_select_s_rich_content_makes_it_and_its_parent_dynamic() {
    // Whether the element's own children are dynamic, and whether its parent's are.
    let dynamic = |source: &str, tag: &str| {
        analyzed(source, |_, lowered, analysis| {
            let find = |name: &str| {
                lowered
                    .nodes
                    .iter_enumerated()
                    .find(|(_, node)| {
                        matches!(&node.kind, NodeKind::Element(el) if el.name.text(source) == name)
                    })
                    .expect("the element")
                    .0
            };
            (analysis.dynamic[find(tag)], analysis.dynamic[find("div")])
        })
    };
    let rich = "<div><select><option><strong>Bold</strong></option></select></div>";
    assert_eq!(dynamic(rich, "option"), (true, true));
    // `mark_subtree_dynamic` marks each enclosing fragment, the select's own included.
    assert_eq!(dynamic(rich, "select"), (true, true));
    let boundary = "<div><select><svelte:boundary><p>a</p></svelte:boundary></select></div>";
    assert_eq!(dynamic(boundary, "select"), (true, true));
    let selected = "<div><selectedcontent></selectedcontent></div>";
    assert_eq!(dynamic(selected, "selectedcontent"), (true, true));
    // Plain options and their text are not rich.
    let plain = "<div><select><optgroup><option>a</option></optgroup></select></div>";
    assert_eq!(dynamic(plain, "select"), (false, false));
    assert_eq!(dynamic(plain, "option"), (false, false));
}

#[test]
fn a_snippet_named_like_a_store_subscription_is_a_declaration_not_a_reference() {
    // svelte 5.57.3 compiles each of these.
    for source in [
        "{#snippet $s()}{/snippet}",
        "<script>let s</script>{#snippet $s()}{/snippet}",
        "{#snippet $s()}{/snippet}{@render $s()}",
    ] {
        analyzed(source, |component, _, analysis| {
            let snippet_names = component.nodes.iter().filter_map(|node| match node {
                rsvelte_svelte_syntax::syntax_tree::TemplateNode::Snippet { name, .. } => {
                    Some(*name)
                }
                _ => None,
            });
            for name in snippet_names {
                assert!(!analysis.expressions.contains_key(&name), "{source}");
            }
        });
    }
}

#[test]
fn a_rule_that_an_element_outside_the_component_completes_is_used() {
    let in_component = "<Box><b class=\"x\"></b></Box>";
    let in_element = "<div class=\"d\"><b class=\"x\"></b></div>";
    let parents = [
        ":global(.box)",
        ":global(.a) :global(.box)",
        ":global(.box), .absent",
        ":host",
        ":root",
    ];
    let subjects = [
        "&",
        "&:hover",
        "& &",
        ":is(&)",
        ":where(&, .absent)",
        ":global(.k)&",
        ":global(.k) &",
        "&:is(:global(.k))",
        ":is(:global(.k))",
        "",
    ];
    let scopes = |markup: &str, style: &str| {
        let source = format!("{markup}<style>{style}</style>");
        analyzed(&source, |_, lowered, analysis| {
            lowered.nodes.iter_enumerated().any(|(identifier, node)| {
                analysis.scoped[identifier]
                    && source[node.span.start_offset as usize..].starts_with("<b")
            })
        })
    };
    for parent in parents {
        for subject in subjects {
            for combinator in [" ", " > ", " + ", " ~ "] {
                let style = format!("{parent} {{ {subject}{combinator}.x {{ color: red }} }}");
                assert!(scopes(in_component, &style), "{style}");
                // No element outside the component is beside one inside an element of it.
                if matches!(combinator, " + " | " ~ ") {
                    assert!(!scopes(in_element, &style), "{style}");
                }
            }
            let style = format!("{parent} {{ {subject} > .absent {{ color: red }} }}");
            assert!(!scopes(in_component, &style), "{style}");
        }
    }
    for subject in subjects {
        for combinator in [" ", " > ", " + ", " ~ "] {
            let style = format!(".absent {{ {subject}{combinator}.x {{ color: red }} }}");
            assert!(!scopes(in_component, &style), "{style}");
        }
    }
}

#[test]
fn a_deeply_nested_selector_is_matched_a_bounded_number_of_times() {
    let depth = 64;
    for name in ["is", "where"] {
        let source = format!(
            "<a>x</a><style>{}a{} {{ color: red }}</style>",
            format!(":{name}(").repeat(depth),
            ")".repeat(depth)
        );
        // Two matches at every level would not end.
        analyzed(&source, |_, _, analysis| {
            assert_eq!(analysis.stylesheet_used, vec![true; depth + 1], "{name}");
        });
    }
}

#[test]
fn nested_selectors_match_each_element_a_bounded_number_of_times() {
    // Without a memory of what was matched, each takes as many steps as there are ways to pick
    // the elements of its levels.
    let (depth, elements) = (12, 60);
    let markup = format!("{}x{}", "<b>".repeat(elements), "</b>".repeat(elements));
    for selector in [
        format!("{}b{}", ":is(".repeat(depth), ") b".repeat(depth)),
        format!("b{}b{}", ":has(".repeat(depth), ")".repeat(depth)),
        vec!["b"; depth].join(" "),
    ] {
        let source = format!("{markup}<style>{selector} {{ color: red }}</style>");
        analyzed(&source, |_, _, analysis| {
            assert!(analysis.stylesheet_used[0], "{selector}");
        });
    }
}

#[test]
fn an_element_that_misses_the_selector_is_not_scoped() {
    for selector in [
        ":is(p).missing",
        "p:has(b).missing",
        "p:not(q b).missing",
        "q, :is(:is(p).missing, q)",
    ] {
        let source = format!("<p><b>x</b></p><style>{selector} {{ color: red }}</style>");
        analyzed(&source, |_, _, analysis| {
            assert!(!analysis.scoped.iter().any(|&scoped| scoped), "{selector}");
        });
    }
}

/// The tags of the elements that the rules of `style` scope in `markup`.
fn scoped_tags(markup: &str, style: &str) -> String {
    let source = format!("{markup}<style>{style}</style>");
    let mut tags = Vec::new();
    analyzed(&source, |_, lowered, analysis| {
        for (identifier, element) in lowered.elements() {
            if analysis.scoped[identifier] {
                tags.push(element.name.text(&source).to_owned());
            }
        }
    });
    tags.join(" ")
}

#[test]
fn an_assumed_argument_scopes_what_its_compounds_hold() {
    let nested = r#"<section class="s"><div class="a"><p class="b">x</p></div></section>"#;
    let siblings =
        r#"<div class="a"><p class="b">x</p><span class="c">y</span><em class="d"></em></div>"#;
    for (markup, selector, scoped) in [
        (nested, "p:is(.f p:not(.x .c))", "section div p"),
        (nested, ".b:is(.f .b:not(.x + .c))", "section div p"),
        (nested, ".b:is(.f ~ .b:not(.x + .c))", "section div p"),
        (nested, ".b:is(.f .a:not(.x .c) .b)", "section div p"),
        (nested, "p:is(.f p:is(.g p:not(.x .c)))", "section div p"),
        (siblings, ".c:where(.f :has(+ .d))", "span em"),
        (siblings, ".c:is(.f :has(+ .d))", "span em"),
        (siblings, "span:is(.f span:has(+ em))", "span em"),
        (nested, "p:is(.f p:not(.c))", "p"),
        (nested, "p:is(.f p:is(.x .c))", "p"),
        (nested, "p:is(.f p:has(.c))", "p"),
        (nested, "p:is(.f .z:not(.x .c))", "p"),
        (nested, "p:is(.f p:not(.x .c)).z", ""),
    ] {
        let style = format!("{selector} {{ color: red }}");
        assert_eq!(scoped_tags(markup, &style), scoped, "{selector}");
    }
}

#[test]
fn a_rule_that_selects_nothing_scopes_no_element_of_its_global_compounds() {
    let markup =
        r#"<div class="a"><p class="b">x</p><span class="c">y</span><em class="d"></em></div>"#;
    for style in [
        ".z { > :global(div) > .c { color: red } }",
        ".a:is(div) ~ em { > :global(div) > .c { color: red } }",
    ] {
        assert_eq!(scoped_tags(markup, style), "", "{style}");
    }
    let style = ".a { > :global(p) ~ .c { color: red } }";
    assert_eq!(scoped_tags(markup, style), "div p span", "{style}");
}
