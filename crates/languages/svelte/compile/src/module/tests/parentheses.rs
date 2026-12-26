use super::{Target, compile};

#[test]
fn a_literal_operand_of_a_member_access_or_call_prints_in_parentheses() {
    // svelte 5.62.0's `compileModule`: esrap ranks a literal below member and call expressions.
    let compiled = compile(
        "a.svelte.js",
        "export const a = [\"a\".length, \"a\"[0], /a/.test(s), true.toString(), null?.x, 1n.x, \
         1 .x, `t`.length, \"a\"(), new (\"a\")(), \"a\"`t`, class extends (\"a\") {}];\n",
        Target::Client,
    );
    let expected = concat!(
        "[\n\t(\"a\").length,\n\t(\"a\")[0],\n\t(/a/).test(s),\n\t(true).toString(),\n",
        "\t(null)?.x,\n\t(1n).x,\n\t(1).x,\n\t`t`.length,\n\t(\"a\")(),\n\tnew (\"a\")(),\n",
        "\t(\"a\")`t`,\n\tclass extends (\"a\") {}\n];\n",
    );
    assert!(compiled.ends_with(expected), "{compiled}");
}

#[test]
fn an_optional_chain_an_assertion_drops_a_pair_around_joins_the_link_after_it() {
    // TypeScript 6.0.3's emit, then svelte 5.62.0's `compileModule`: a pair around a chain is kept.
    let compiled = compile(
        "a.svelte.ts",
        "export const a = [(x?.y as any)?.(), (x?.y as any)?.z, ((x?.y) as any)?.(), \
         (x?.y as any).z, (x?.y)?.z, ((x?.y as A) as B)?.z, (x?.y! as any)?.z];\n",
        Target::Client,
    );
    let expected = concat!(
        "[\n\tx?.y?.(),\n\tx?.y?.z,\n\t(x?.y)?.(),\n\t(x?.y).z,\n\t(x?.y)?.z,\n",
        "\tx?.y?.z,\n\tx?.y?.z\n];\n",
    );
    assert!(compiled.ends_with(expected), "{compiled}");
}

#[test]
fn a_function_class_or_object_operand_and_await_s_unary_operand_print_in_parentheses() {
    // svelte 5.62.0's `compileModule`: esrap ranks function, class and object expressions below
    // member and call expressions, and unary and update expressions below `await`. It writes
    // `function ()` where this printer writes `function()`.
    for path in ["a.svelte.js", "a.svelte.ts"] {
        let compiled = compile(
            path,
            "export async function f() {\n\treturn [new function () {}(), !function () {}(), \
             function () {}.x, function () {}`t`, class {}.x, new class {}(), ({}).x, ({})(), \
             class extends function () {} {}, typeof function () {}, await -x, await x++, \
             await !x, await await x];\n}\n",
            Target::Client,
        );
        let expected = concat!(
            "\treturn [\n\t\tnew (function() {})(),\n\t\t!(function() {})(),\n",
            "\t\t(function() {}).x,\n\t\t(function() {})`t`,\n\t\t(class {}).x,\n",
            "\t\tnew (class {})(),\n\t\t({}).x,\n\t\t({})(),\n",
            "\t\tclass extends (function() {}) {},\n\t\ttypeof function() {},\n",
            "\t\tawait (-x),\n\t\tawait (x++),\n\t\tawait (!x),\n\t\tawait await x\n\t];\n}\n",
        );
        assert!(compiled.ends_with(expected), "{path}: {compiled}");
    }
}
