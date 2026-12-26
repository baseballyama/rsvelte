/// The code of the error `parse` raises, and its offset.
fn rejected(source: &str) -> (String, u32) {
    let error = crate::parse::parse(source).expect_err(source);
    (error.code.to_string(), error.span.start_offset)
}

#[test]
fn a_javascript_component_that_parses_as_typescript_is_a_javascript_error() {
    // Svelte 5.62.0 suggests `lang="ts"` with a `js_parse_error` where its parser stopped.
    for (source, at) in [
        ("<p>{x as any}</p>", 6),
        ("{x satisfies T}", 3),
        ("{x!}", 2),
        ("<script>let x: number = 1;</script>", 13),
    ] {
        assert_eq!(
            rejected(source),
            ("js_parse_error".to_owned(), at),
            "{source}"
        );
    }
}

#[test]
fn a_component_that_does_not_parse_as_typescript_keeps_its_error() {
    // From svelte 5.62.0: the TypeScript reading fails too, or the component is TypeScript, or it
    // holds no TypeScript.
    for (source, at) in [
        ("{x as any}<div>", 3),
        ("{x as any}{y as}", 3),
        ("{x as any}<style>p{</style>", 3),
        ("<script lang=\"ts\"></script>{x y}", 30),
        ("{x y}", 3),
    ] {
        assert_eq!(
            rejected(source),
            ("expected_token".to_owned(), at),
            "{source}"
        );
    }
}

#[test]
fn every_kind_of_typescript_node_gets_the_suggestion() {
    // Guards the finder's test on oxc's `TS…` names: one source per node type, from svelte
    // 5.62.0, which suggests `lang="ts"` for each and not for `abstract`, which has no node.
    let hint = " (did you forget to add `lang=\"ts\"`?)";
    for (source, suggested) in [
        ("<script>f<T>();</script>", true),
        ("<script>const g = <T,>(x: T) => x;</script>", true),
        ("<script>enum E { A }</script>", true),
        ("<script>interface I {}</script>", true),
        ("<script>type T = 1;</script>", true),
        (
            "<script>class C { constructor(private x) {} }</script>",
            true,
        ),
        ("<script>let x!: number;</script>", true),
        ("<script>const h = f<string>;</script>", true),
        ("<script>declare const x: 1;</script>", true),
        ("<script>function f(this: Window) {}</script>", true),
        ("{#each xs as x: number}{/each}", true),
        ("{@const y = x as number}", true),
        ("<script>abstract class C {}</script>", false),
    ] {
        let error = crate::parse::parse(source).expect_err(source);
        assert_eq!(error.code, "js_parse_error", "{source}");
        assert_eq!(
            error.message.contains(hint),
            suggested,
            "{source}: {}",
            error.message
        );
    }
}
