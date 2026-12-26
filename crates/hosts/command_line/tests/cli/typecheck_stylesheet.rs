//! `rsvelte typecheck` of the CSS language service's parse errors and lint warnings in a
//! component's `<style>`.

use crate::typecheck::Native;
use crate::typecheck_events::check;

/// An unknown property and an empty rule in plain CSS, which svelte-check 4.7.8 reports as
/// these two warnings, and a sheet in `PostCSS`, where it reports nothing.
#[test]
fn typecheck_reports_the_stylesheet_lint_warnings() {
    let report = check(&[
        (
            "src/A.svelte",
            "<p class=\"a\">a</p>\n<style>\n\t.a { colr: red; }\n\t.a {}\n</style>\n",
        ),
        (
            "src/B.svelte",
            "<p class=\"a\">a</p>\n<style lang=\"postcss\">\n\t.a { colr: red; }\n</style>\n",
        ),
    ]);
    assert_eq!(
        report,
        "src/A.svelte(3,7): warning unknownProperties: Unknown property: 'colr'\n\
         src/A.svelte(4,2): warning emptyRules: Do not use empty rulesets\n"
            .native()
    );
}

/// The CSS language service's parse errors, which svelte-check 4.7.8 reports as these lines, in
/// its order, also in a sheet the Svelte compiler rejects and in a language it reads as CSS.
#[test]
fn typecheck_reports_the_stylesheet_parse_errors() {
    let report = check(&[
        (
            "src/B.svelte",
            "<p>a</p>\n<style>\n\tp { color }\n\tp { b: rgb(1, 2 }\n\t@media screen and { p { \
             color: red; } }\n</style>\n",
        ),
        (
            "src/D.svelte",
            "<p>a</p>\n<style lang=\"foo\">\n\tp { color }\n</style>\n",
        ),
    ]);
    assert_eq!(
        report,
        "src/B.svelte(3,6): error css_empty_declaration: Declaration cannot be empty\n\
         https://svelte.dev/e/css_empty_declaration\n\
         src/B.svelte(4,9): error css-semicolonexpected: semi-colon expected\n\
         src/B.svelte(3,12): error css-colonexpected: colon expected\n\
         src/B.svelte(5,20): error css-lparentexpected: ( expected\n\
         src/D.svelte(3,6): error css_empty_declaration: Declaration cannot be empty\n\
         https://svelte.dev/e/css_empty_declaration\n\
         src/D.svelte(4,1): error css-semicolonexpected: semi-colon expected\n\
         src/D.svelte(3,12): error css-colonexpected: colon expected\n\
         \n\
         Found 7 errors in 2 files.\n"
            .native()
    );
}

/// SCSS and Less, which the CSS language service reads with their own parsers: svelte-check
/// 4.7.8 reports these lines, and in Less also the Svelte compiler's error.
#[test]
fn typecheck_reports_the_scss_and_less_parse_errors() {
    let report = check(&[
        (
            "src/E.svelte",
            "<p>a</p>\n<style lang=\"scss\">\n\t$a: 1px;\n\tp { color }\n\t@each $k on a { \
             }\n\t.b { @extend .c !foo; }\n\t.d { colr: $a; }\n</style>\n",
        ),
        (
            "src/F.svelte",
            "<p>a</p>\n<style lang=\"less\">\n\t@a: 1px;\n\tp { color }\n\t.m(@x) when { \
             }\n\t.d { colr: @a; }\n</style>\n",
        ),
    ]);
    assert_eq!(
        report,
        "src/E.svelte(4,12): error css-colonexpected: colon expected\n\
         src/E.svelte(7,7): warning unknownProperties: Unknown property: 'colr'\n\
         src/F.svelte(4,6): error css_empty_declaration: Declaration cannot be empty\n\
         https://svelte.dev/e/css_empty_declaration\n\
         src/F.svelte(6,17): error css-ruleorselectorexpected: at-rule or selector expected\n\
         src/F.svelte(6,13): error css-semicolonexpected: semi-colon expected\n\
         src/F.svelte(4,12): error css-colonexpected: colon expected\n\
         \n\
         Found 5 errors in 2 files.\n"
            .native()
    );
}
