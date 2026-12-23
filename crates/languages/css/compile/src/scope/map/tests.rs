use rsvelte_kernel::source::positions::Span;

use super::{base64, json};

#[test]
fn base64_pads_like_btoa() {
    assert_eq!(base64(b"a"), "YQ==");
    assert_eq!(base64(b"ab"), "YWI=");
    assert_eq!(base64(b"abc"), "YWJj");
}

// `new MagicString(s)` with `remove(0, 7)`, `appendLeft(10, '.x')`, `remove(12, 20)` and a
// location at 12, then `generateMap({ includeContent: true, source: 'a/App.svelte', file:
// 'a/App.svelte' }).toString()` in magic-string 0.30.21.
#[test]
fn a_map_matches_magic_string() {
    let source = "<style>p {}\n</style>";
    let edits = [(10, 10, ".x")];
    assert_eq!(
        json(source, "a/App.svelte", &edits, Span::new(7, 12), &[12]),
        "{\"version\":3,\"file\":\"App.svelte\",\"sources\":[\"App.svelte\"],\"sourcesConten\
         t\":[\"<style>p {}\\n</style>\"],\"names\":[],\"mappings\":\"AAAO,KAAG;\"}"
    );
}
