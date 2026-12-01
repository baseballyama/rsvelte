//! The scripts the plugin keeps as written, as its parser for them throws, and the ones it formats.

use super::*;

#[test]
fn a_script_babel_rejects_is_kept_as_written_and_the_rest_formatted() {
    // Expected output from Prettier 3.10.1 with prettier-plugin-svelte 4.2.0.
    // Babel no longer throws on a `break` or `continue` without a target.
    for (source_text, expected) in [
        (
            "<script>\n\tfunction f() { continue; }\n</script>\n",
            "<script>\n  function f() {\n    continue;\n  }\n</script>\n",
        ),
        (
            "<script>\n\tfunction f() { break nope; }\n</script>\n",
            "<script>\n  function f() {\n    break nope;\n  }\n</script>\n",
        ),
    ] {
        assert_eq!(formatted(source_text), expected, "{source_text:?}");
    }
    // tsc gives both duplicates one code, and Babel throws only on the private name.
    let script = "<script>\n\tclass A { #a; #a; }\n\tlet   x =  1\n</script>\n";
    assert_eq!(
        formatted(&format!("{script}<div   class=\"a\"  >{{x+1}}</div>\n")),
        format!("{script}\n<div class=\"a\">{{x + 1}}</div>\n")
    );
    assert_eq!(
        formatted("<script>\n\tlet a; let a;\n</script>\n<p>x</p>\n"),
        "<script>\n  let a;\n  let a;\n</script>\n\n<p>x</p>\n"
    );
    // Babel allows `super` outside every function, and not in one that is no method.
    let script = "<script>\n\tclass C extends B { m() { return function () { super.m(); }; } }\n\
        \tlet   x =  1\n</script>\n";
    assert_eq!(
        formatted(&format!("{script}<p>{{x}}</p>\n")),
        format!("{script}\n<p>{{x}}</p>\n")
    );
    assert_eq!(
        formatted("<script>\n\tsuper.m();\n\tlet   x =  1\n</script>\n<p>{x}</p>\n"),
        "<script>\n  super.m();\n  let x = 1;\n</script>\n\n<p>{x}</p>\n"
    );
    // Babel no longer reads `assert` import attributes; Prettier's TypeScript parser does.
    let script = "<script>\n\timport d from './d.json' assert { type: 'json' };\n</script>\n";
    assert_eq!(
        formatted(&format!("{script}<p>{{d}}</p>\n")),
        format!("{script}\n<p>{{d}}</p>\n")
    );
    assert_eq!(
        formatted(
            "<script lang=\"ts\">\nimport d from './d.json' assert { type: 'json' };\n</script>\n"
        ),
        "<script lang=\"ts\">\n  import d from \"./d.json\" assert { type: \"json\" };\n</script>\n"
    );
    // tsc's checker reports the error, which typescript-estree does not ask for.
    assert_eq!(
        formatted("<script lang=\"ts\">\n\tfunction f() { continue; }\n</script>\n<p>x</p>\n"),
        "<script lang=\"ts\">\n  function f() {\n    continue;\n  }\n</script>\n\n<p>x</p>\n"
    );
}

#[test]
fn a_name_declared_twice_in_the_template_is_formatted_where_svelte_s_parser_reads_it() {
    // Expected output from Prettier 3.9.10 with prettier-plugin-svelte 4.1.1: Svelte's parser
    // checks no pattern, nor two tags against each other, nor a script against the template.
    for (source_text, expected) in [
        (
            "{#each xs as x}{@const a = x}{@const a = x}{/each}\n",
            "{#each xs as x}{@const a = x}{@const a = x}{/each}\n",
        ),
        (
            "{@const a = x}{@const a = x}\n",
            "{@const a = x}{@const a = x}\n",
        ),
        ("{@const {a, a} = x}\n", "{@const { a, a } = x}\n"),
        (
            "{#each xs as {a, b: a}}{/each}\n",
            "{#each xs as { a, b: a }}{/each}\n",
        ),
        (
            "<script>let a;</script>{@const a = 1}\n",
            "<script>\n  let a;\n</script>\n\n{@const a = 1}\n",
        ),
    ] {
        assert_eq!(formatted(source_text), expected, "{source_text:?}");
    }
    // It checks the names of a function and of a snippet's parameters, and throws.
    for source_text in [
        "{#snippet s(a, a)}{/snippet}\n",
        "{@const f = () => { let a; let a; }}\n",
        "{#each xs as {a = () => { let b; let b; }}}{/each}\n",
    ] {
        refusal(source_text);
    }
}

#[test]
fn each_script_the_plugin_s_parser_throws_on_is_kept_as_written() {
    // Expected output from Prettier 3.9.10 with prettier-plugin-svelte 4.1.1: `babel-ts` throws on
    // both modifier orders, which the compiler rejects too.
    let module = "<script module>\n\tclass C { readonly static a = 1; }\n</script>\n";
    let instance = "<script>\n\tclass D { static private b = 1; }\n\tlet   x =  1\n</script>\n";
    let source_text = format!("{module}{instance}<p   >{{x}}</p>\n");
    assert_eq!(
        crate::task::format(&source_text, &Options::default()).expect("prints"),
        format!("{module}\n{instance}\n<p>{{x}}</p>\n")
    );
    // Babel throws on `accessor declare`, and not on `declare accessor`, which tsc reports as 1243
    // too.
    let source_text = "<script>\n\tclass C { accessor declare a; }\n</script>\n";
    assert_eq!(
        crate::task::format(source_text, &Options::default()).expect("prints"),
        source_text
    );
    // The compiler lets these pass. typescript-eslint throws on its own check of an initializer
    // after `!` and of an ambient generator, and Babel on an optional accessor.
    for source_text in [
        "<script lang=\"ts\">\nlet x!: number = 1;\n</script>\n",
        "<script lang=\"ts\">\ndeclare function* g(): void;\n</script>\n",
        "<script>\n\tclass C {\n\t\taccessor x?: number;\n\t}\n</script>\n",
    ] {
        assert_eq!(
            crate::task::format(source_text, &Options::default()).expect("prints"),
            source_text
        );
    }
}

#[test]
fn a_function_declared_as_a_statement_s_body_is_formatted_unless_babel_throws_on_it() {
    // Expected output from Prettier 3.9.10 with prettier-plugin-svelte 4.1.1.
    for (body, expected) in [
        ("if (true) function g() {}", "if (true) function g() {}"),
        ("lbl: function g() {}", "lbl: function g() {}"),
        ("for (;;) function g() {}", "for (;;) function g() {}"),
        ("if (x) function* g() {}", "if (x) function* g() {}"),
        (
            "if (x) function g() {} else function h() {}",
            "if (x) function g() {}\n  else function h() {}",
        ),
    ] {
        assert_eq!(
            crate::task::format(
                &format!("<script>\n\t{body}\n\tlet   x =  1\n</script>\n"),
                &Options::default()
            )
            .expect("prints"),
            format!("<script>\n  {expected}\n  let x = 1;\n</script>\n"),
            "{body:?}"
        );
    }
    // Babel throws on an async one, so the plugin keeps the script as written; typescript-estree
    // does not.
    for body in ["if (x) async function g() {}", "lbl: async function g() {}"] {
        let script = format!("<script>\n\t{body}\n\tlet   x =  1\n</script>\n");
        assert_eq!(
            crate::task::format(&script, &Options::default()).expect("prints"),
            script,
            "{body:?}"
        );
    }
    for (source_text, expected) in [
        (
            "<script lang=\"ts\">\n\tif (x) async function g() {}\n</script>\n",
            "<script lang=\"ts\">\n  if (x) async function g() {}\n</script>\n",
        ),
        (
            "<script lang=\"ts\">\n\tif (x) declare function f(): void;\n</script>\n",
            "<script lang=\"ts\">\n  if (x) declare function f(): void;\n</script>\n",
        ),
    ] {
        assert_eq!(
            crate::task::format(source_text, &Options::default()).expect("prints"),
            expected,
            "{source_text:?}"
        );
    }
}

#[test]
fn a_script_is_formatted_as_typescript_reads_it() {
    // Expected output from Prettier 3.9.10 with prettier-plugin-svelte 4.1.1: `babel-ts` keeps a
    // numeric key quoted, though the component reads a script without `lang` as JavaScript.
    for source_text in [
        "<script>\n  let { \"0\": a } = $props();\n</script>\n",
        "<script lang=\"ts\">\n  let { \"0\": a } = $props();\n</script>\n",
    ] {
        assert_eq!(
            crate::task::format(source_text, &Options::default()).expect("prints"),
            source_text
        );
    }
}

#[test]
fn arguments_in_a_class_keeps_a_script_babel_reads_and_formats_one_typescript_reads() {
    // Expected output from Prettier 3.10.1 with prettier-plugin-svelte 4.2.0.
    for (member, typescript) in [
        ("x = arguments", "x = arguments;"),
        ("x = () => arguments", "x = () => arguments;"),
        ("static { arguments; }", "static {\n      arguments;\n    }"),
        ("accessor x = arguments", "accessor x = arguments;"),
        ("x = (arguments = 1)", "x = (arguments = 1);"),
        (
            "static { (() => arguments); }",
            "static {\n      () => arguments;\n    }",
        ),
        (
            "static { var arguments; }",
            "static {\n      var arguments;\n    }",
        ),
        (
            "static { try {} catch (arguments) {} }",
            "static {\n      try {\n      } catch (arguments) {}\n    }",
        ),
        ("x = class arguments {}", "x = class arguments {};"),
        (
            "static { function arguments() {} }",
            "static {\n      function arguments() {}\n    }",
        ),
    ] {
        for open in ["<script>", "<script module>"] {
            let script = format!("{open}\n\tclass A {{ {member} }}\n\tlet   x =  1\n</script>\n");
            assert_eq!(
                formatted(&format!("{script}<p>{{x}}</p>\n")),
                format!("{script}\n<p>{{x}}</p>\n"),
                "{open} {member:?}"
            );
        }
        assert_eq!(
            formatted(&format!(
                concat!(
                    "<script lang=\"ts\">\n\tclass A {{ {} }}\n\tlet   x =  1\n</script>\n",
                    "<p>{{x}}</p>\n"
                ),
                member
            )),
            format!(
                concat!(
                    "<script lang=\"ts\">\n  class A {{\n    {}\n  }}\n  let x = 1;\n</script>\n\n",
                    "<p>{{x}}</p>\n"
                ),
                typescript
            ),
            "{member:?}"
        );
    }
}

#[test]
fn every_error_in_a_script_decides_whether_the_plugin_keeps_it() {
    // Expected output from Prettier 3.10.1 with prettier-plugin-svelte 4.2.0: an error the parser
    // reads on does not hide a later one it throws on.
    let script = |open: &str, body: &str| format!("<script{open}>\n\t{body}\n</script>\n");
    let module = "\tclass A { x = arguments }\n\tlet   m =  1";
    let instance = "\tclass B { x = arguments }\n\tlet   x =  1";
    assert_eq!(
        formatted(&format!(
            "{}{}<p>{{x}}</p>\n",
            script(" module lang=\"ts\"", module.trim_start()),
            script("", instance.trim_start())
        )),
        format!(
            "<script module lang=\"ts\">\n  class A {{\n    x = arguments;\n  }}\n  let m = 1;\n\
            </script>\n\n{}\n<p>{{x}}</p>\n",
            script("", instance.trim_start())
        )
    );
    let instance = script("", "class A { static { arguments } }\n\tlet   x =  1");
    let module = script(" module", "class A { y = () => arguments }\n\tlet   m =  1");
    assert_eq!(
        formatted(&format!("{instance}{module}<p>{{x}}</p>\n")),
        format!("{module}\n{instance}\n<p>{{x}}</p>\n")
    );
    for head in ["if (1) function g() {}", "label: function g() {}"] {
        let kept = script(
            "",
            &format!("{head}\n\tclass A {{ y = arguments }}\n\tlet   x =  1"),
        );
        assert_eq!(
            formatted(&format!("{kept}<p>{{x}}</p>\n")),
            format!("{kept}\n<p>{{x}}</p>\n"),
            "{head:?}"
        );
    }
}

#[test]
fn whitespace_ecmascript_does_not_allow_keeps_a_script_babel_reads() {
    // Expected output from Prettier 3.10.1 with prettier-plugin-svelte 4.2.0: `babel-ts` throws on
    // U+0085 and U+200B between tokens, and the `typescript` parser reads them as whitespace.
    for space in ['\u{85}', '\u{200B}'] {
        for code in [format!("let a{space}= 1;"), format!("{space}let a = 1;")] {
            for open in ["<script>", "<script module>"] {
                let script = format!("{open}\n\t{code}\n\tlet   x =  1\n</script>\n");
                assert_eq!(
                    formatted(&format!("{script}<p>{{x}}</p>\n")),
                    format!("{script}\n<p>{{x}}</p>\n"),
                    "{script:?}"
                );
            }
        }
        assert_eq!(
            formatted(&format!(
                "<script lang=\"ts\">\n\tlet a{space}= 1;\n\tlet   x =  1\n</script>\n{}",
                "<p>{x}</p>\n"
            )),
            "<script lang=\"ts\">\n  let a = 1;\n  let x = 1;\n</script>\n\n<p>{x}</p>\n"
        );
        for code in [format!("let a = \"x{space}y\";"), format!("// x{space}y")] {
            let source_text =
                format!("<script>\n\t{code}\n\tlet   x =  1\n</script>\n<p>{{x}}</p>\n");
            assert_eq!(
                formatted(&source_text),
                format!("<script>\n  {code}\n  let x = 1;\n</script>\n\n<p>{{x}}</p>\n"),
                "{source_text:?}"
            );
        }
    }
}

#[test]
fn a_script_s_lang_or_type_picks_the_plugin_s_parser() {
    // Expected output from Prettier 3.10.1 with prettier-plugin-svelte 4.2.0: `lang`, or else
    // `type`, without `text/`, is `typescript` or `ts` for the `typescript` parser, which formats
    // the script; `babel-ts` throws on U+0085 between tokens and keeps it.
    for (attributes, typescript) in [
        ("lang=\"typescript\"", true),
        ("type=\"text/typescript\"", true),
        ("type=\"ts\"", true),
        ("lang=\"text/ts\"", true),
        ("lang=\"\" type=\"ts\"", true),
        ("lang=\"tsx\"", false),
        ("type=\"text/javascript\"", false),
        ("lang=\"js\"", false),
    ] {
        let open = format!("<script {attributes}>");
        let source_text =
            format!("{open}\n\tlet a\u{85}= 1;\n\tlet   x =  1\n</script>\n<p>{{x}}</p>\n");
        let expected = if typescript {
            format!("{open}\n  let a = 1;\n  let x = 1;\n</script>\n\n<p>{{x}}</p>\n")
        } else {
            source_text.replace("</script>\n", "</script>\n\n")
        };
        assert_eq!(formatted(&source_text), expected, "{attributes}");
    }
}

#[test]
fn a_javascript_error_svelte_s_parser_raises_in_the_template_fails_the_format() {
    // prettier-plugin-svelte 4.2.0 throws Svelte's error with these first lines: it takes the
    // scripts out, and Svelte's parser reads the template's expressions.
    for (expression, message) in [
        ("x\u{85}+ 1", "Unexpected character '\u{85}'"),
        ("x\u{200B}+ 1", "Unexpected character '\u{200B}'"),
        ("010", "Invalid number"),
        ("\"\\01\"", "Octal literal in strict mode"),
    ] {
        // acorn also rejecting the script or its `generics` first, which the plugin takes out or
        // keeps as text, changes nothing.
        for script in [
            "<script>\n\tlet   x =  1",
            "<script>\n\tlet a\u{85}= 1;",
            "<script lang=\"ts\" generics=\"T extends\u{85}string\">\n\tlet x: T;",
        ] {
            let source_text = format!("{script}\n</script>\n<p>{{{expression}}}</p>\n");
            let error =
                crate::task::format(&source_text, &Options::default()).expect_err(&source_text);
            assert_eq!(
                (
                    &*error.code,
                    error.message.lines().next().unwrap_or_default()
                ),
                ("js_parse_error", message),
                "{source_text:?}"
            );
        }
    }
}

#[test]
fn acorn_does_not_read_a_script_s_generics() {
    // Expected output from Prettier 3.10.1 with prettier-plugin-svelte 4.2.0: Svelte only strips
    // `generics`, so what acorn would reject there does not fail the format.
    for generics in [
        "T extends\u{85}string",
        "T extends\u{200B}string",
        "T extends '\\01'",
        "T extends 08",
    ] {
        let open = format!("<script lang=\"ts\" generics=\"{generics}\">");
        assert_eq!(
            formatted(&format!(
                "{open}\n\tlet   x: T =  1\n</script>\n<p>{{x}}</p>\n"
            )),
            format!("{open}\n  let x: T = 1;\n</script>\n\n<p>{{x}}</p>\n"),
            "{generics:?}"
        );
    }
}
