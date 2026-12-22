//! A style sheet that does not parse, which upstream's fixtures do not cover. Positions are where
//! `svelte`'s `compile` reports the same input's error; the code and message are rsvelte's.

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Severity;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::LineIndex;

use crate::{Configuration, LintSettings};

/// Each finding's line, 1-based column and message.
fn lint(code: &str) -> Vec<(u32, u32, String)> {
    let mut registry = Registry::new();
    crate::register_artifacts(&mut registry);
    let mut configuration = Configuration::new(LintSettings::default());
    configuration
        .rule("svelte/valid-compile", Severity::Error, &[], &[])
        .expect("configures");
    let document = Document::new("test.svelte".to_owned(), code.to_owned()).expect("small");
    let context = DocumentContext::new(&document, registry.artifacts());
    let lines = LineIndex::new(code);
    crate::lint(&context, &configuration)
        .expect("parses")
        .into_iter()
        .map(|f| {
            let at = lines.line_column(f.diagnostic.span.start_offset);
            (at.line, at.column + 1, f.diagnostic.message)
        })
        .collect()
}

const BROKEN: &str = "<style>\n  .foo > {} \n</style>\n";

#[test]
fn reports_the_style_sheet_error_as_the_only_finding() {
    let found = lint(&format!("<p>x</p>\n{BROKEN}"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].1), (3, 10), "{found:?}");
    assert!(found[0].2.ends_with("(css_selector_invalid)"), "{found:?}");
}

#[test]
fn the_style_sheet_error_wins_over_an_earlier_analysis_error() {
    let found = lint(&format!(
        "<script>\n  let $x = 1;\n</script>\n<p>x</p>\n{BROKEN}"
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].0, found[0].1), (6, 10), "{found:?}");
}

#[test]
fn a_style_in_another_language_is_not_parsed() {
    let found = lint(&format!(
        "<p>x</p>\n{}",
        BROKEN.replace("<style>", "<style lang=\"scss\">")
    ));
    assert_eq!(found, []);
}

/// Each finding's code, line and 0-based column, as `svelte`'s `compile` prints its warnings.
fn codes(code: &str) -> Vec<(String, u32, u32)> {
    let mut found: Vec<_> = lint(code)
        .into_iter()
        .map(|(line, column, message)| {
            let code = message
                .rsplit_once('(')
                .expect("a code")
                .1
                .trim_end_matches(')')
                .to_owned();
            (code, line, column - 1)
        })
        .collect();
    found.sort_by_key(|a| (a.1, a.2));
    found
}

#[test]
fn checks_attributes_as_the_compiler_does() {
    let code = "<div tabindex></div>
<div tabindex=\"1\"></div>
<div tabindex=\"+2e0\"></div>
<div tabindex=\"abc\"></div>
<div tabindex={3}></div>
<td scope=\"row\"></td>
<th scope=\"row\"></th>
<svelte:element this={\"td\"} scope=\"x\" accesskey=\"k\"></svelte:element>
<svelte:element this=\"{tag}\"></svelte:element>
<svelte:element this=\"td\"></svelte:element>
<div ACCESSKEY=\"a\" TabIndex=\"0x1\"></div>
";
    let expected = [
        ("a11y_no_noninteractive_tabindex", 1, 0),
        ("a11y_positive_tabindex", 1, 5),
        ("a11y_no_noninteractive_tabindex", 2, 0),
        ("a11y_positive_tabindex", 2, 5),
        ("a11y_no_noninteractive_tabindex", 3, 0),
        ("a11y_positive_tabindex", 3, 5),
        ("a11y_no_noninteractive_tabindex", 5, 0),
        ("a11y_misplaced_scope", 6, 4),
        ("a11y_accesskey", 8, 38),
        ("svelte_element_invalid_this", 10, 16),
        ("a11y_accesskey", 11, 5),
        ("a11y_positive_tabindex", 11, 19),
    ];
    let expected: Vec<_> = expected
        .iter()
        .map(|&(code, line, column)| (code.to_owned(), line, column))
        .collect();
    assert_eq!(codes(code), expected);
}

#[test]
fn codes_separated_by_wide_spaces() {
    let found = codes(
        "<!-- svelte-ignore a11y_autofocus\u{3000}a11y_accesskey\u{a0}x -->\n<div \
            accesskey=\"x\"></div>\n",
    );
    assert_eq!(found, []);
}

/// Seconds to lint `code`. A file of 16000 warnings takes well under one when no per-warning
/// work scans the whole file, and tens when it does.
fn seconds(code: String, comment_directive: bool) -> f64 {
    let mut registry = Registry::new();
    crate::register_artifacts(&mut registry);
    let mut configuration = Configuration::new(LintSettings::default());
    configuration
        .rule("svelte/valid-compile", Severity::Error, &[], &[])
        .expect("configures");
    if comment_directive {
        configuration
            .rule("svelte/comment-directive", Severity::Error, &[], &[])
            .expect("configures");
    }
    let document = Document::new("test.svelte".to_owned(), code).expect("small");
    let context = DocumentContext::new(&document, registry.artifacts());
    assert!(
        context
            .get::<crate::computation::CompiledForLint>()
            .is_some()
    );
    let started = std::time::Instant::now();
    crate::lint(&context, &configuration).expect("parses");
    started.elapsed().as_secs_f64()
}

const MANY: usize = 16000;

#[test]
fn many_ignored_warnings_take_linear_time() {
    let code = "<!-- svelte-ignore a11y_missing_attribute -->\n<img src=\"x\">\n".repeat(MANY);
    let seconds = seconds(code, false);
    assert!(seconds < 5.0, "{seconds}");
}

#[test]
fn many_line_directives_take_linear_time() {
    let code =
        "<!-- eslint-disable-next-line svelte/valid-compile -->\n<img src=\"x\">\n".repeat(MANY);
    let seconds = seconds(code, true);
    assert!(seconds < 5.0, "{seconds}");
}

#[test]
fn many_ignored_script_warnings_take_linear_time() {
    let mut lets = String::new();
    for i in 0..MANY {
        lets.push_str("// svelte-ignore export_let_unused\nexport let a");
        lets.push_str(&i.to_string());
        lets.push_str(";\n");
    }
    let seconds = seconds(format!("<script>\n{lets}</script>\n"), false);
    assert!(seconds < 5.0, "{seconds}");
}

/// The error a file reports, as `svelte`'s `compile` prints it: code, line, 0-based column.
/// What `code` reports besides svelte 5.62's deprecations, which any legacy syntax in a case adds.
fn first_error(code: &str) -> Vec<(String, u32, u32)> {
    let mut found = codes(code);
    found.retain(|(code, ..)| !code.ends_with("_deprecated"));
    found
}

#[test]
fn scope_errors_come_before_template_errors() {
    assert_eq!(
        first_error("<slot name={x}></slot><script>let $x=1</script>\n"),
        [("dollar_prefix_invalid".to_owned(), 1, 34)]
    );
}

#[test]
fn scope_errors_come_before_an_earlier_await() {
    assert_eq!(
        first_error("<script>\n  let x = await f(); let $y = 1;\n</script>\n"),
        [("dollar_prefix_invalid".to_owned(), 2, 25)]
    );
}

#[test]
fn the_module_script_comes_before_the_instance_script() {
    assert_eq!(
        first_error(
            "<script>\n  let $x = 1;\n</script>\n<script module>\n  let $m = 1;\n</script>\n"
        ),
        [("dollar_prefix_invalid".to_owned(), 5, 6)]
    );
}

#[test]
fn dollar_names_where_the_compiler_rejects_them() {
    let at = |code: &str| first_error(code);
    let dollar = |line, column| vec![("dollar_prefix_invalid".to_owned(), line, column)];
    // A function in the instance is deeper than the scopes check, and legacy mode does not walk it.
    assert_eq!(
        at("<script>\n  function f() { let $z = 1; }\n</script>\n"),
        []
    );
    assert_eq!(
        at("<script>\n  const f = () => { let $z = 1; };\n</script>\n"),
        []
    );
    // Runes mode, from a rune or from a store-free `$state`, walks it.
    assert_eq!(
        at("<script>\n  function f() { let $z = 1; }\n  $state;\n</script>\n"),
        dollar(2, 21)
    );
    assert_eq!(
        at("<script>\n  let x = $state(0);\n  function f() { let $z = 1; }\n</script>\n"),
        dollar(3, 21)
    );
    assert_eq!(at("<script>\n  { let $z = 1; }\n</script>\n"), dollar(2, 8));
    assert_eq!(
        at("<script module>\n  function f() { let $z = 1; }\n</script>\n"),
        dollar(2, 21)
    );
    assert_eq!(
        at("<script>\n  import $i from \"x\";\n</script>\n"),
        dollar(2, 9)
    );
    assert_eq!(
        at("<script>\n  class $C {}\n  function $f() {}\n</script>\n"),
        dollar(2, 8)
    );
    assert_eq!(
        at("<script>\n  let x = $state(0);\n  class $C {}\n</script>\n"),
        dollar(3, 8)
    );
    assert_eq!(
        at(
            "<script lang=\"ts\">\n  import type { $T } from \"x\";\n  try {} catch ($e) \
                {}\n</script>\n"
        ),
        dollar(3, 16)
    );
    assert_eq!(
        at("{#each [] as $e}{$e}{/each}\n{#snippet $s()}{/snippet}\n"),
        []
    );
}

#[test]
fn a_store_subscription_is_no_rune() {
    let code = "<script>\n  import { writable } from \"svelte/store\";\n  const state = \
        writable(0);\n  $state;\n  export let a;\n</script>\n";
    assert_eq!(codes(code), [("export_let_unused".to_owned(), 5, 13)]);
    let code = "<script>\n  let { state } = $props();\n  $state;\n</script>\n";
    assert_eq!(codes(code), []);
}

#[test]
fn unused_exports_named_by_an_export_list() {
    let unused = |line, column| vec![("export_let_unused".to_owned(), line, column)];
    assert_eq!(
        codes("<script>\n  let a;\n  export { a };\n</script>\n"),
        unused(2, 6)
    );
    assert_eq!(
        codes("<script>\n  export let a;\n  export { a as b };\n</script>\n"),
        unused(2, 13)
    );
    assert_eq!(
        codes(
            "<script>\n  const c = 1;\n  function f() {}\n  export { c, f };\n  var v;\n  export { \
                v as w };\n</script>\n"
        ),
        unused(5, 6)
    );
}

#[test]
fn a_let_directive_shadows_an_export() {
    assert_eq!(
        first_error("<script>\n  export let a;\n</script>\n<Foo let:a>{a}</Foo>\n"),
        [("export_let_unused".to_owned(), 2, 13)]
    );
    assert_eq!(
        first_error("<script>\n  export let a;\n</script>\n<Foo let:b>{a}</Foo>\n"),
        []
    );
}

#[test]
fn a_slot_in_a_shadow_root_is_an_element() {
    assert_eq!(
        codes(
            "<template shadowrootmode=\"open\"><slot name={x} tabindex=\"0\"></slot></template>\n"
        ),
        [("a11y_no_noninteractive_tabindex".to_owned(), 1, 32)]
    );
}

#[test]
fn an_empty_block_is_empty_by_javascript_trim() {
    assert_eq!(
        codes("{#if x}\u{feff}{/if}\n{#if y}\u{85}{/if}\n"),
        [("block_empty".to_owned(), 1, 7)]
    );
}

#[test]
fn analysis_errors_that_silence_every_warning() {
    let only = |code: &str, line, column| vec![(code.to_owned(), line, column)];
    let cases = [
        (
            "<svelte:window accesskey=\"x\" />\n",
            only("illegal_element_attribute", 1, 15),
        ),
        (
            "<svelte:window on:resize={f}>\n</svelte:window>\n",
            only("svelte_meta_invalid_content", 1, 29),
        ),
        (
            "<svelte:body onclick={f} class=\"x\" />\n",
            only("svelte_body_illegal_attribute", 1, 25),
        ),
        (
            "<svelte:document onclick={f} {...rest} />\n",
            only("illegal_element_attribute", 1, 29),
        ),
        (
            "<div>{@const a = 1}</div>\n",
            only("const_tag_invalid_placement", 1, 5),
        ),
        (
            "{#if x}{@const a = 1}{a}{/if}\n<Foo>{@const b = 1}{b}</Foo>\n<Foo><div \
                slot=\"s\">{@const c = 1}{c}</div></Foo>\n",
            Vec::new(),
        ),
        (
            "<script>\n  let x = $state(0);\n  export let a;\n</script>\n",
            only("legacy_export_invalid", 3, 2),
        ),
        (
            "<script>\n  let { a } = $props();\n  let { b } = $props();\n</script>\n",
            only("props_duplicate", 3, 14),
        ),
        (
            "<script>\n  let x = $state(0);\n  function f() { const p = $props(); }\n</script>\n",
            only("props_invalid_placement", 3, 27),
        ),
        (
            "<svelte:head><title lang=\"en\">x</title></svelte:head>\n",
            only("title_illegal_attribute", 1, 20),
        ),
    ];
    for (code, expected) in cases {
        assert_eq!(first_error(code), expected, "{code}");
    }
}

#[test]
fn a_template_error_of_the_compiler_in_legacy_mode() {
    assert_eq!(
        first_error("<script>\n  export let x;\n</script>\n<p><svelte:self /></p>{x}\n"),
        [("svelte_self_invalid_placement".to_owned(), 4, 3)]
    );
}

#[test]
fn what_the_port_does_not_compile_is_no_error() {
    assert_eq!(
        first_error("<svelte:options runes={false} />\n<p>x</p>\n"),
        []
    );
}

#[test]
fn an_error_raised_only_while_generating_code_is_no_error() {
    let code = concat!(
        "<svelte:options runes />\n<C>\n  {@const foo = 1}\n",
        "  {#snippet p()}{foo}{/snippet}\n</C>\n",
    );
    assert_eq!(first_error(code), []);
}

#[test]
fn a_rune_out_of_place_fails_the_compile_in_runes_mode() {
    assert_eq!(
        first_error("<script>\n\tfunction a(x) {}\n\ta($state(1));\n</script>\n"),
        [("state_invalid_placement".to_owned(), 3, 3)]
    );
    assert_eq!(
        first_error("<script>\n\tlet a = $state(1);\n</script>\n{$derived.by(() => a)}\n"),
        [("state_invalid_placement".to_owned(), 4, 1)]
    );
}

/// The messages of a component with a `postcss` style, as `found` answers whether a `PostCSS`
/// configuration exists and `settings` configure the rule.
fn postcss_messages(found: bool, settings: LintSettings) -> Vec<String> {
    let mut registry = Registry::new();
    crate::register_artifacts(&mut registry);
    registry.provide::<crate::project::PostcssConfiguration>("test", |_| true, move |_| found);
    let mut configuration = Configuration::new(settings);
    configuration
        .rule("svelte/valid-compile", Severity::Error, &[], &[])
        .expect("configures");
    let code = "<p>x</p>\n<style lang=\"postcss\">\n  .unused { color: red; }\n</style>\n";
    let document = Document::new("test.svelte".to_owned(), code.to_owned()).expect("small");
    let context = DocumentContext::new(&document, registry.artifacts());
    crate::lint(&context, &configuration)
        .expect("parses")
        .into_iter()
        .map(|f| f.diagnostic.message)
        .collect()
}

#[test]
fn a_postcss_style_compiles_only_with_a_configuration_to_transform_it() {
    assert_eq!(postcss_messages(true, LintSettings::default()).len(), 1);
    assert_eq!(postcss_messages(false, LintSettings::default()), [""; 0]);
    let disabled: LintSettings =
        serde_json::from_str(r#"{"compileOptions":{"postcss":false}}"#).expect("settings");
    assert_eq!(postcss_messages(true, disabled), [""; 0]);
}

#[test]
fn an_await_outside_an_async_function_fails_the_parse_in_either_mode() {
    let error = vec![("js_parse_error".to_owned(), 2, 15)];
    assert_eq!(
        first_error("<script lang=\"ts\">\nfunction h() { await g(); }\n</script>\n"),
        error
    );
    assert_eq!(
        first_error("<script>\nfunction h() { await g(); }\nlet a = $state(1);\n</script>\n"),
        error
    );
}

#[test]
fn names_the_component_self_as_a_compile_without_a_filename_does() {
    let found = lint("<script>\n  let x = $state(0);\n</script>\n{#if x}<svelte:self />{/if}\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].2.contains("`import Self from './Self.svelte'`"),
        "{found:?}"
    );
}

#[test]
fn reports_the_validation_errors_upstream_raises_in_legacy_mode() {
    assert_eq!(
        codes("<Test a={$store.a} />\n"),
        [("global_reference_invalid".to_owned(), 1, 9)]
    );
    assert_eq!(
        codes("{#each [1] as item}{@const a = item}{@const a = item}{/each}\n"),
        [("declaration_duplicate".to_owned(), 1, 44)]
    );
}

#[test]
fn leaves_out_the_validation_errors_upstream_raises_only_in_runes_mode() {
    assert_eq!(
        codes("{#each [1, 2] as item}<input bind:value={item}>{/each}\n"),
        []
    );
    assert_eq!(
        codes("<script>\n  import { noop } from 'svelte/internal';\n  noop();\n</script>\n"),
        []
    );
}

#[test]
fn a_svelte_ignore_comment_raises_nothing_as_upstream_blanks_it() {
    let runes = "<script>\n  let x = $state(0);\n</script>\n";
    assert_eq!(
        codes(&format!(
            "{runes}<!-- svelte-ignore not-a-code -->\n<p>{{x}}</p>\n"
        )),
        []
    );
    assert_eq!(
        codes(&format!(
            "{runes}<!-- svelte-ignore a11y-missing-attribute -->\n<p>{{x}}</p>\n"
        )),
        []
    );
}

#[test]
fn an_export_let_error_waits_for_the_errors_inside_it() {
    assert_eq!(
        codes("<script>\n  export let x = $bindable(1);\n</script>\n{x}\n"),
        [("bindable_invalid_location".to_owned(), 2, 17)]
    );
}

#[test]
fn a_dollar_dollar_member_of_legacy_props_is_an_illegal_name() {
    // ESLint 10.14.0 with eslint-plugin-svelte 3.23.1 and svelte 5.57.3.
    let cases: &[(&str, (u32, u32))] = &[
        (
            "<script>\nexport let a;\nconsole.log($$restProps.$$slots);\n</script>\n",
            (3, 25),
        ),
        (
            "<script>\nexport let a;\n</script>\n{$$restProps.$$slots}\n",
            (4, 14),
        ),
        (
            "<script>\nexport let a;\nconsole.log($$props.$$slots);\n</script>\n",
            (3, 21),
        ),
        (
            "<script>\nexport let a;\n</script>\n{$$props.$$x}\n",
            (4, 10),
        ),
    ];
    for &(source, at) in cases {
        let found = lint(source);
        assert_eq!(found.len(), 1, "{source} {found:?}");
        assert_eq!((found[0].0, found[0].1), at, "{source}");
        assert!(
            found[0].2.ends_with("(props_illegal_name)"),
            "{source} {found:?}"
        );
    }
}
