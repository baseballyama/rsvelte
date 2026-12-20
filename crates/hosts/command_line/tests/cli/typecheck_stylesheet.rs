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
