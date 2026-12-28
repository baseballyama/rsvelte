use rsvelte_kernel::source::document::Document;

use super::super::tests::lint_with;

/// Svelte lets these TypeScript grammar errors pass; typescript-eslint throws them at the
/// declaration.
#[test]
fn a_grammar_error_svelte_lets_pass_fails_the_parse() {
    for (source, message, column) in [
        (
            "<script lang=\"ts\">\nlet x!: number = 1;\n</script>\n",
            "Parsing error: Declarations with initializers cannot also have definite assignment \
             assertions.",
            4,
        ),
        (
            "<script lang=\"ts\">\ndeclare function* g(): void;\n</script>\n",
            "Parsing error: Generators are not allowed in an ambient context.",
            0,
        ),
    ] {
        let document =
            Document::new("App.svelte".to_owned(), source.to_owned()).expect("a small document");
        let (json, _) = lint_with("svelte/valid-compile", &document, |_| {});
        let finding = &json["findings"][0];
        assert_eq!(finding["message"].as_str(), Some(message), "{source}");
        assert_eq!(finding["start"]["line"].as_u64(), Some(2), "{source}");
        assert_eq!(
            finding["start"]["column"].as_u64(),
            Some(column),
            "{source}"
        );
    }
}

/// tsc's scanner rejects what the compiler rejects only in its analysis, in its own words.
#[test]
fn a_legacy_octal_or_a_source_import_fails_the_parse() {
    for (script, message, column) in [
        ("let e = '\\8';", "Escape sequence '\\8' is not allowed.", 9),
        (
            "let e = 'abc\\251def';",
            "Octal escape sequences are not allowed. Use the syntax '\\xa9'.",
            12,
        ),
        (
            "let e = 0755;",
            "Octal literals are not allowed. Use the syntax '0o755'.",
            8,
        ),
        ("import source w from './w.js';", "'=' expected.", 14),
    ] {
        let source = format!("<script>\n{script}\n</script>\n<b>x</b>\n");
        let document = Document::new("App.svelte".to_owned(), source).expect("a small document");
        let (json, _) = lint_with("svelte/valid-compile", &document, |_| {});
        let finding = &json["findings"][0];
        let expected = format!("Parsing error: {message}");
        assert_eq!(finding["message"].as_str(), Some(&*expected), "{script}");
        assert_eq!(
            finding["start"]["column"].as_u64(),
            Some(column),
            "{script}"
        );
    }
}

/// typescript-eslint throws its own checks of these, which oxc reports with tsc's codes.
#[test]
fn a_check_typescript_eslint_makes_fails_the_parse() {
    for (script, message, column) in [
        (
            "class C { @d constructor() {} }",
            "Decorators are not valid here.",
            10,
        ),
        (
            "({ static m() {} });",
            "'static' modifier cannot be used here.",
            3,
        ),
        (
            "readonly let x = 1;",
            "'readonly' modifier can only appear on a property declaration or index signature.",
            0,
        ),
        (
            "({ readonly m() {} });",
            "'readonly' modifier can only appear on a property declaration or index signature.",
            3,
        ),
        (
            "const o = { readonly a: 1 };",
            "'readonly' modifier cannot be used here.",
            12,
        ),
        (
            "class C { static accessor constructor = 1; }",
            "'(' expected.",
            38,
        ),
        (
            "a?.b!.c`d`;",
            "Tagged template expressions are not permitted in an optional chain.",
            0,
        ),
        (
            "public function f() {}",
            "'public' modifier cannot appear on a module or namespace element.",
            0,
        ),
        (
            "class C { accessor 'constructor' = 1; }",
            "Classes may not have a field named 'constructor'.",
            19,
        ),
        (
            "a?.b`c`;",
            "Tagged template expressions are not permitted in an optional chain.",
            0,
        ),
        (
            "import(a, b, c);",
            "Dynamic import requires exactly one or two arguments.",
            13,
        ),
    ] {
        let source = format!("<script lang=\"ts\">\n{script}\n</script>\n");
        let document = Document::new("App.svelte".to_owned(), source).expect("a small document");
        let (json, _) = lint_with("svelte/valid-compile", &document, |_| {});
        let finding = &json["findings"][0];
        let expected = format!("Parsing error: {message}");
        assert_eq!(
            finding["message"].as_str(),
            Some(&*expected),
            "{script}: {json}"
        );
        assert_eq!(
            finding["start"]["column"].as_u64(),
            Some(column),
            "{script}"
        );
    }
    // It checks a tag in an optional chain, which a `!` ends, and lets a template right after
    // `?.` through.
    for script in ["a?.`b`;", "a?.b!`c`;"] {
        let source = format!("<script lang=\"ts\">\n{script}\n</script>\n");
        let document = Document::new("App.svelte".to_owned(), source).expect("a small document");
        let (json, _) = lint_with("svelte/valid-compile", &document, |_| {});
        let parse_error = |f: &serde_json::Value| {
            f["message"]
                .as_str()
                .is_some_and(|m| m.starts_with("Parsing error"))
        };
        let findings = json["findings"].as_array().expect("findings");
        assert!(!findings.iter().any(parse_error), "{script}: {json}");
    }
}

/// typescript-eslint throws on an abstract property's initializer at the initializer.
#[test]
fn an_abstract_initializer_fails_the_parse_at_the_initializer() {
    for (path, source, column) in [
        ("a.svelte.js", "class K {\n\tabstract a = 1;\n}\n", 14),
        (
            "App.svelte",
            "<script>\nclass K {\n\tabstract a = 1;\n}\n</script>\n<p>{K}</p>\n",
            14,
        ),
    ] {
        let document = Document::new(path.to_owned(), source.to_owned()).expect("a small document");
        let (json, _) = lint_with("svelte/no-svelte-internal", &document, |_| {});
        let finding = &json["findings"][0];
        assert_eq!(
            finding["message"].as_str(),
            Some("Parsing error: Abstract property cannot have an initializer."),
            "{path}"
        );
        assert_eq!(finding["start"]["column"].as_u64(), Some(column), "{path}");
    }
}

/// Each of these fails the parse where `line:column` says; a JavaScript syntax error, which oxc
/// words and places, by its code alone.
fn assert_parse_error(source: &str, message: &str, (line, column): (u64, u64)) {
    let document =
        Document::new("App.svelte".to_owned(), source.to_owned()).expect("a small document");
    let (json, _) = lint_with("svelte/no-svelte-internal", &document, |_| {});
    let finding = &json["findings"][0];
    let javascript = "https://svelte.dev/e/js_parse_error";
    if message.ends_with(javascript) {
        let raised = finding["message"].as_str().unwrap_or_default();
        assert!(
            raised.ends_with(javascript),
            "{source}: {raised}, where svelte says {message} at {line}:{column}"
        );
        return;
    }
    assert_eq!(finding["message"].as_str(), Some(message), "{source}");
    assert_eq!(finding["start"]["line"].as_u64(), Some(line), "{source}");
    assert_eq!(
        finding["start"]["column"].as_u64(),
        Some(column),
        "{source}"
    );
}

/// acorn rejects two parameters of the same name as it parses the template.
#[test]
fn a_parameter_clash_in_the_template_fails_the_parse() {
    assert_parse_error(
        "<script>\n\tlet c = 0;\n</script>\n\n{#if ((a, a) => a)(c, 1)}<b>y</b>{/if}\n",
        "Parsing error: Argument name clash\nhttps://svelte.dev/e/js_parse_error",
        (5, 10),
    );
}

/// tsc's parser rejects a private name in an optional chain, which acorn and oxc read.
#[test]
fn a_private_name_in_an_optional_chain_fails_the_parse() {
    assert_parse_error(
        "<script>\nclass K {\n\t#v = 1;\n\tf(o) { return o?.a.#v; }\n}\n</script>\n<p>{K}</p>\n",
        "Parsing error: An optional chain cannot contain private identifiers.",
        (4, 20),
    );
}

/// typescript-eslint throws an ambient initializer of a variable, not of a class property.
#[test]
fn an_ambient_initializer_fails_the_parse_only_on_a_variable() {
    let document = Document::new(
        "a.svelte.js".to_owned(),
        "declare let x = 1;\nclass K {\n\tdeclare a = 1;\n}\n".to_owned(),
    )
    .expect("a small document");
    let (json, _) = lint_with("svelte/no-svelte-internal", &document, |_| {});
    let finding = &json["findings"][0];
    assert_eq!(
        finding["message"].as_str(),
        Some("Parsing error: Initializers are not permitted in ambient contexts.")
    );
    assert_eq!(finding["start"]["column"].as_u64(), Some(12));
    let document = Document::new(
        "a.svelte.js".to_owned(),
        "class K {\n\tdeclare a = 1;\n}\nexport { K };\n".to_owned(),
    )
    .expect("a small document");
    let (json, _) = lint_with("svelte/no-svelte-internal", &document, |_| {});
    assert_eq!(json["findings"].as_array().map(Vec::len), Some(0), "{json}");
}

/// With no template expression after the script, TypeScript expects an open `}` at the end.
#[test]
fn an_open_brace_at_a_scripts_end_is_expected_at_the_documents_end() {
    assert_parse_error(
        "<script>\n\tlet a = {\n</script>\n\n<b>x</b>\n",
        "Parsing error: '}' expected.",
        (6, 0),
    );
}

/// tsc reads `?` after a rest element of an arrow's parameters as a conditional, and expects an
/// expression after it.
#[test]
fn an_optional_rest_element_in_an_arrows_parameters_expects_an_expression_after_the_question_mark()
{
    for (script, at) in [
        ("const g = ([...a?]) => {};", 35),
        ("const g = ({...a?}) => {};", 35),
        ("const g = ([...a ?]) => {};", 36),
    ] {
        assert_parse_error(
            &format!("<script lang=\"ts\">{script}</script>"),
            "Parsing error: Expression expected.",
            (1, at),
        );
    }
}

/// tsc reports a name or an expression missing at the end of the file right after the last token.
#[test]
fn a_missing_node_at_a_scripts_end_is_reported_after_the_last_token() {
    assert_parse_error(
        "<script>\n  let a = (\n</script>\n",
        "Parsing error: Expression expected.",
        (2, 11),
    );
    assert_parse_error(
        "<script>class A { b() { return true; } } new A().</script>",
        "Parsing error: Identifier expected.",
        (1, 49),
    );
    assert_parse_error(
        "<script>const a = </script><p></p>",
        "Parsing error: Expression expected.",
        (1, 17),
    );
}

/// svelte-eslint-parser blanks the markup after a script but keeps its line breaks, so a string
/// left open at the script's end runs to the end of that line, and a template to the end of the
/// document; template code after the script starts on a line of its own.
#[test]
fn a_string_or_a_template_left_open_fails_the_parse_where_it_stops() {
    let string = "Parsing error: Unterminated string literal.";
    let template = "Parsing error: Unterminated template literal.";
    for (source, message, at) in [
        ("<script>let y = \"a;</script>\n<p>x</p>\n", string, (1, 28)),
        ("<script>let y = \"a\nlet z;</script>\n", string, (1, 18)),
        (
            "<script>let y = \"a;</script>\n<p>{y}</p>\n",
            string,
            (1, 19),
        ),
        ("<script>let y = `a;</script>\n<p>x</p>\n", template, (3, 0)),
        (
            "<script lang=\"ts\">let y = `a;\n</script>\n",
            template,
            (3, 0),
        ),
        ("<script>let y = \"a\\\n</script>\n", string, (2, 9)),
        (
            "<script lang=\"ts\">let y = \"a\u{2028}</script>\n",
            string,
            (2, 9),
        ),
        (
            "<script lang=\"ts\">let y = 1; /* a</script>",
            "Parsing error: '*/' expected.",
            (1, 42),
        ),
    ] {
        assert_parse_error(source, message, at);
    }
}

/// tsc's parser rejects an instantiation expression before a property access, which
/// typescript-eslint 8.73.0 throws at the type arguments; an element access and parentheses are
/// fine.
#[test]
fn an_instantiation_expression_before_a_property_access_fails_the_parse() {
    let message =
        "Parsing error: An instantiation expression cannot be followed by a property access.";
    for (script, column) in [
        ("a<number>.c;", 1),
        ("a?.b<number>.c`d`;", 4),
        ("new a<number>.c;", 5),
        ("a<b<number>.c>.d;", 3),
        ("f<typeof a<number>.c>();", 10),
        ("a<number>.c;\nimport();", 1),
    ] {
        assert_parse_error(
            &format!("<script lang=\"ts\">\nlet a: any;\n{script}\n</script>\n"),
            message,
            (3, column),
        );
    }
    for script in ["a<number>[0];", "(a<number>).c;"] {
        let source = format!("<script lang=\"ts\">\nlet a: any;\n{script}\n</script>\n");
        let document = Document::new("App.svelte".to_owned(), source).expect("a small document");
        let (json, _) = lint_with("svelte/no-svelte-internal", &document, |_| {});
        assert_eq!(
            json["findings"].as_array().map(Vec::len),
            Some(0),
            "{script}: {json}"
        );
    }
}

/// The lint task reads a legacy octal as ts.compile does, in TypeScript's words.
#[test]
fn a_legacy_octal_fails_the_parse_in_typescript_s_words() {
    for (script, message, column) in [
        (
            "let o = 00010;",
            "Octal literals are not allowed. Use the syntax '0o10'.",
            8,
        ),
        (
            "let o = - 010;",
            "Octal literals are not allowed. Use the syntax '-0o10'.",
            9,
        ),
    ] {
        assert_parse_error(
            &format!("<script lang=\"ts\">\nlet a: any;\n{script}\n</script>\n"),
            &format!("Parsing error: {message}"),
            (3, column),
        );
    }
}

/// typescript-eslint 8.73.0 throws the first error of tsc's scanner and parser, so a legacy octal
/// that oxc reads wins over a later parser error.
#[test]
fn a_legacy_octal_before_a_parser_error_fails_the_parse_first() {
    for (script, message) in [
        (
            "let y = 08;\na<number>.c;",
            "Decimals with leading zeros are not allowed.",
        ),
        (
            "let o = 0777;\na<number>.c;",
            "Octal literals are not allowed. Use the syntax '0o777'.",
        ),
    ] {
        assert_parse_error(
            &format!("<script lang=\"ts\">\nlet a: any;\n{script}\n</script>\n"),
            &format!("Parsing error: {message}"),
            (3, 8),
        );
    }
}

/// typescript-eslint checks the tree after tsc's parse, so a legacy octal wins over its check
/// wherever it is.
#[test]
fn a_legacy_octal_after_a_check_of_the_tree_fails_the_parse_first() {
    assert_parse_error(
        "<script lang=\"ts\">\nlet d: any;\nclass C { @d m(): void; m() {} }\nlet y = 08;\n\
         </script>\n",
        "Parsing error: Decimals with leading zeros are not allowed.",
        (4, 8),
    );
}

/// typescript-eslint 8.73.0 throws on a decorator of a method without a body, which tsc's checker
/// reports and Svelte's parser lets pass, at the decorator.
#[test]
fn a_decorator_on_a_method_without_a_body_fails_the_parse() {
    let overload = "Parsing error: A decorator can only decorate a method implementation, not an \
                    overload.";
    let not_valid = "Parsing error: Decorators are not valid here.";
    for (class, message) in [
        ("class C { @d m(): void; m() {} }", overload),
        ("abstract class C { @d abstract m(): void; }", overload),
        ("declare class C { @d m(): void; }", overload),
        ("class C { @d static m(): void; static m() {} }", overload),
        ("const C = class { @d m(): void; m() {} };", overload),
        ("class C { @d get x(): number; }", not_valid),
        ("class C { @d set x(v: number); }", not_valid),
    ] {
        let column = class.find('@').expect("a decorator") as u64;
        assert_parse_error(
            &format!("<script lang=\"ts\">\n{class}\n</script>\n<p>{{C}}</p>\n"),
            message,
            (2, column),
        );
    }
}

/// typescript-estree allows a decorator on a parameter only of a constructor, a method or a
/// setter with a body, in a class declaration.
#[test]
fn a_decorator_on_a_parameter_fails_the_parse_where_typescript_estree_refuses_it() {
    let message = "Parsing error: Decorators are not valid here.";
    for class in [
        "class C { m(@d a: number): void; m(a: number) {} }",
        "abstract class C { abstract m(@d a: number): void; }",
        "class C { constructor(@d a: number); constructor(a: number) {} }",
        "const C = class { m(@d a: number) {} };",
        "class C { m() { return { n(@d a: number) {} }; } }",
    ] {
        let column = class.find('@').expect("a decorator") as u64;
        assert_parse_error(
            &format!("<script lang=\"ts\">\n{class}\n</script>\n<p>{{C}}</p>\n"),
            message,
            (2, column),
        );
    }
    for class in [
        "class C { m(@d a: number) {} }",
        "class C { constructor(@d a: number) {} }",
        "class C { set x(@d v: number) {} }",
    ] {
        let source = format!("<script lang=\"ts\">\n{class}\n</script>\n<p>{{C}}</p>\n");
        let document = Document::new("App.svelte".to_owned(), source).expect("a small document");
        let (json, _) = lint_with("svelte/no-svelte-internal", &document, |_| {});
        assert_eq!(
            json["findings"].as_array().map(Vec::len),
            Some(0),
            "{class}: {json}"
        );
    }
}

/// A plain script with TypeScript syntax, which the compiler rejects and typescript-eslint reads,
/// gets the same checks of the tree.
#[test]
fn a_plain_script_with_types_gets_the_checks_of_the_tree() {
    for (class, message, column) in [
        (
            "class C { #x = 1; m(o: C) { return o?.#x; } }",
            "Parsing error: An optional chain cannot contain private identifiers.",
            38,
        ),
        (
            "const C = class { m(@d a: number) {} };",
            "Parsing error: Decorators are not valid here.",
            20,
        ),
    ] {
        assert_parse_error(
            &format!("<script>\n{class}\n</script>\n"),
            message,
            (2, column),
        );
    }
}

/// tsc reports a private name in an optional chain as it parses, in source order with its
/// scanner's errors and before typescript-eslint's checks of the tree.
#[test]
fn a_private_name_in_an_optional_chain_fails_the_parse_in_source_order() {
    let chain = "class C6 { #p = 1; m(o: any) { return o?.#p; } }";
    for (before, after, line) in [
        ("", "let o = 08;", 3),
        ("class C1 { @d m(): void; m() {} }\n", "", 4),
    ] {
        assert_parse_error(
            &format!("<script lang=\"ts\">\nlet d: any;\n{before}{chain}\n{after}\n</script>\n"),
            "Parsing error: An optional chain cannot contain private identifiers.",
            (line, 41),
        );
    }
}

/// tsc rejects an optional chain in the callee of `new` as it parses, before the template's code.
#[test]
fn an_optional_chain_after_new_fails_the_parse() {
    for open in ["<script>", "<script lang=\"ts\">"] {
        assert_parse_error(
            &format!("{open}\nlet a: any;\nnew a?.b!`c`;\n</script>\n<p>{{a}}</p>\n"),
            "Parsing error: Invalid optional chain from new expression. Did you mean to call \
             'a()'?",
            (3, 5),
        );
    }
}

/// typescript-eslint throws a method's `declare` or `readonly`, which Svelte's parser reads before
/// type parameters, at the modifier.
#[test]
fn a_modifier_svelte_reads_on_a_generic_method_fails_the_parse() {
    for (member, message) in [
        (
            "readonly set m<T>(v: T) {}",
            "'readonly' modifier can only appear on a property declaration or index signature.",
        ),
        (
            "readonly get m<T>() { return 1; }",
            "'readonly' modifier can only appear on a property declaration or index signature.",
        ),
        (
            "declare m<T>() {}",
            "'declare' modifier cannot appear on class elements of this kind.",
        ),
    ] {
        assert_parse_error(
            &format!(
                "<script lang=\"ts\">\n\tclass B {{}}\n\texport class C extends B {{\n\
                 \t\t{member}\n\t}}\n</script>\n"
            ),
            &format!("Parsing error: {message}"),
            (4, 2),
        );
    }
}

/// typescript-eslint checks the scripts' tree, so an error of the same kind in a template
/// expression does not come before a script's.
#[test]
fn a_check_of_the_tree_in_a_template_expression_leaves_the_script_s_first() {
    for (template, script, message) in [
        (
            "class C { readonly m<T>() {} }",
            "class D { x!: number = 1; }",
            "Declarations with initializers cannot also have definite assignment assertions.",
        ),
        (
            "class C { x!: number = 1; }",
            "class D { readonly m<T>() {} }",
            "'readonly' modifier can only appear on a property declaration or index signature.",
        ),
    ] {
        assert_parse_error(
            &format!(
                "<p>{{(() => {{ {template} return 1; }})()}}</p>\n<script lang=\"ts\">\n{script}\n\
                 </script>\n"
            ),
            &format!("Parsing error: {message}"),
            (3, 10),
        );
    }
}
