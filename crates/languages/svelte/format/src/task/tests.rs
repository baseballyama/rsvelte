use rsvelte_kernel::computation::pipeline::{RunOptions, Sharing, run};

use super::*;

fn task_output(source_text: &str) -> TaskOutput {
    let mut registry = Registry::new();
    register(&mut registry);
    let document = Document::new("A.svelte", source_text).expect("small");
    let result = run(
        &registry,
        &[document],
        &RunOptions {
            tasks: &[TASK],
            sharing: Sharing::Shared,
            threads: Some(1),
        },
    )
    .expect("valid plugins")
    .remove(0);
    result.outputs.into_iter().next().expect("the task ran").1
}

#[test]
fn the_task_writes_what_format_gives_and_reports_what_it_refuses() {
    let source_text = "<script>let a=1</script>\n<p   class='x'>{a}</p>\n";
    let output = task_output(source_text);
    assert_eq!(output.files.len(), 1);
    assert_eq!(
        format(source_text, &Options::default()).expect("formats"),
        output.files[0].text
    );
    let source_text = "<p>{</p>";
    let output = task_output(source_text);
    let error = format(source_text, &Options::default()).expect_err("does not parse");
    let reported = output.diagnostics.first().expect("the task reports it");
    assert_eq!(
        (&error.code, &error.message, error.span),
        (&reported.code, &reported.message, reported.span)
    );
    assert!(output.files.is_empty());
}

#[test]
fn format_refuses_what_acorn_throws_on_in_the_template_as_the_task_does() {
    // Svelte's acorn throws on a decorator in a JavaScript component, and so the plugin does.
    let source_text = "<p>{class A { @d m() {} }}</p>\n";
    let error = format(source_text, &Options::default()).expect_err("acorn throws");
    let reported = task_output(source_text);
    let reported = reported.diagnostics.first().expect("the task reports it");
    assert!(
        error.message.starts_with("Unexpected character '@'"),
        "{}",
        error.message
    );
    assert_eq!(
        (&error.code, &error.message, error.span),
        (&reported.code, &reported.message, reported.span)
    );
}

// The plugin cuts each sheet at the first `</style\s*>` inside it, and Svelte rejects the rest as
// markup with these errors, as Prettier 3.10.3 with prettier-plugin-svelte 4.2.0 reports.
#[test]
fn a_sheet_the_plugin_cuts_at_a_closing_tag_inside_it_reports_the_markup_error() {
    for (source_text, code) in [
        (
            "<p class=\"a\">x</p>\n<style>.a { content: \"a</style>b\" }</style>\n",
            "element_invalid_closing_tag",
        ),
        (
            "<p class=\"a\">x</p>\n<style>/* </style > */ .a { color: red }</style>\n",
            "expected_token",
        ),
    ] {
        let error = format(source_text, &Options::default()).expect_err(source_text);
        assert_eq!(error.code, code, "{source_text}");
    }
    // A `</style` the plugin does not read as a closing tag is the sheet's.
    let source_text = "<p class=\"a\">x</p>\n<style>.a { content: \"</styles>\" }</style>\n";
    format(source_text, &Options::default()).expect("the sheet is whole");
}

// The plugin reads a script the compiler rejects with `babel-ts`, and keeps the body of one Babel
// throws on as it is, as the units of `ts_class_modifiers_3100_3203` record.
#[test]
fn a_script_the_compiler_rejects_is_formatted_as_the_plugin_reads_it() {
    for (source_text, formatted) in [
        (
            "<script>\n\tclass C {\n\t\tprivate m() {}\n\t}\n</script>\n",
            "<script>\n  class C {\n    private m() {}\n  }\n</script>\n",
        ),
        (
            "<script>\n\tclass C {\n\t\toverride m() {}\n\t}\n</script>\n",
            "<script>\n\tclass C {\n\t\toverride m() {}\n\t}\n</script>\n",
        ),
        // Prettier's TypeScript parser, which reads `lang="ts"`, accepts it.
        (
            "<script lang=\"ts\">\n\tclass C {\n\t\toverride m() {}\n\t}\n</script>\n",
            "<script lang=\"ts\">\n  class C {\n    override m() {}\n  }\n</script>\n",
        ),
        (
            "<script>\n\tclass B {}\n\tclass C extends B {\n\t\toverride m() {}\n\t}\n</script>\n",
            "<script>\n  class B {}\n  class C extends B {\n    override m() {}\n  }\n</script>\n",
        ),
    ] {
        let output = task_output(source_text);
        assert_eq!(output.files[0].text, formatted, "{source_text}");
        let text = format(source_text, &Options::default()).expect(source_text);
        assert_eq!(text, formatted, "{source_text}");
    }
    // TypeScript rejects it too, so the plugin prints it as written.
    let source_text = "<script>\n\tlet x = ;\n</script>\n";
    assert_eq!(
        format(source_text, &Options::default()).expect(source_text),
        source_text
    );
    assert_eq!(task_output(source_text).files[0].text, source_text);
}

// Babel throws on a private name a static and an instance member share, so the plugin keeps that
// JavaScript body as written; typescript-estree reads on, as the test262 units record.
#[test]
fn a_private_name_a_static_and_an_instance_member_share_is_kept_from_babels_typescript_parser() {
    let class = "\tclass C {\n\t\tset #f(v) {}\n\t\tstatic get #f() {}\n\t}\n";
    let source_text = format!("<script>\n{class}</script>\n");
    assert_eq!(
        format(&source_text, &Options::default()).expect(&source_text),
        source_text
    );
    let source_text = format!("<script lang=\"ts\">\n{class}</script>\n");
    assert_eq!(
        format(&source_text, &Options::default()).expect(&source_text),
        concat!(
            "<script lang=\"ts\">\n",
            "  class C {\n    set #f(v) {}\n    static get #f() {}\n  }\n",
            "</script>\n"
        )
    );
}

#[test]
fn the_task_formats_a_script_whose_generics_acorn_would_reject() {
    // prettier-plugin-svelte 4.2.0 formats each: Svelte only strips `generics`.
    for generics in [
        "T extends\u{85}string",
        "T extends\u{200B}string",
        "T extends '\\01'",
        "T extends 08",
    ] {
        let source_text = format!(
            "<script lang=\"ts\" generics=\"{generics}\">\n\tlet x: T;\n</script>\n<p>{{x}}</p>\n"
        );
        let output = task_output(&source_text);
        assert_eq!(
            (output.files.first().map(|file| file.text.as_str())),
            Some(
                format(&source_text, &Options::default())
                    .expect("formats")
                    .as_str()
            ),
            "{source_text:?}"
        );
    }
}

// prettier-plugin-svelte throws where svelte's parser does: at a `<svelte:element>` without `this`.
#[test]
fn a_svelte_element_without_this_is_refused_as_the_plugin_refuses_it() {
    let source_text = "<script lang=\"ts\">\n</script>\n\n<svelte:element />\n";
    let error = format(source_text, &Options::default()).expect_err("svelte throws");
    assert_eq!(error.code, "svelte_element_missing_this");
    let output = task_output(source_text);
    assert_eq!(output.diagnostics[0].code, "svelte_element_missing_this");
}
