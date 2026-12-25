//! `rsvelte typecheck` of the CSS language service's lint warnings in a component's `<style>`.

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
