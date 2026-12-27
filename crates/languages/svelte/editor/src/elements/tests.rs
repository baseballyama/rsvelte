use super::*;

#[test]
fn the_data_comes_from_the_server_the_oracle_installs() {
    let package = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../tools/oracle/package.json"
    ));
    let pinned = package
        .split("\"svelte-language-server\": \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the oracle pins svelte-language-server");
    let header = include_str!("vendor/data.rs")
        .lines()
        .next()
        .expect("a header");
    assert_eq!(
        header
            .strip_prefix("// svelte-language-server ")
            .and_then(|rest| rest.split(',').next()),
        Some(pinned),
        "{header}: the oracle installs svelte-language-server {pinned}; run `node \
         tools/oracle/oracle.ts html-data`"
    );
}

/// The language service's documentation: the description, the browsers' support and the
/// references, apart by blank lines, with the support's words alone where markdown is not shown.
#[test]
fn documents_an_element_as_the_language_service_does() {
    let root = element("HTML").expect("html is described");
    let plain = root.documentation(false).expect("documented");
    let mut parts = plain.split("\n\n");
    assert!(
        parts
            .next()
            .is_some_and(|description| description.contains("root"))
    );
    assert!(parts.next().is_some_and(|support| !support.contains("![")));
    assert_eq!(
        parts.next(),
        Some("MDN Reference: https://developer.mozilla.org/docs/Web/HTML/Reference/Elements/html")
    );
    let markdown = root.documentation(true).expect("documented");
    assert!(markdown.ends_with(
        "[MDN Reference](https://developer.mozilla.org/docs/Web/HTML/Reference/Elements/html)"
    ));
    assert!(markdown.contains("![Baseline icon](data:"));
}

#[test]
fn leaves_out_the_global_attributes_of_svelte_options() {
    assert!(attributes("svelte:options").all(|a| a.entry.name() != "class"));
    assert!(attributes("div").any(|a| a.entry.name() == "class"));
}
