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
         tools/oracle/oracle.ts stylesheet-data`"
    );
}

/// Lookups search the names in order.
#[test]
fn names_are_sorted() {
    let sorted = |names: &mut dyn Iterator<Item = &str>| {
        let names: Vec<_> = names.collect();
        names.windows(2).all(|pair| pair[0] < pair[1])
    };
    assert!(sorted(&mut data::PROPERTIES.iter().map(|e| e.name)));
    assert!(sorted(&mut data::AT_RULES.iter().map(|e| e.name)));
    assert!(sorted(&mut data::PSEUDO_ELEMENTS.iter().copied()));
}

/// The description, the browsers' support, the syntax and the references, markdown's syntax
/// escaped where it is shown.
#[test]
fn documents_a_property_as_the_language_service_does() {
    let color = property("color").expect("color is described");
    assert_eq!(
        color.documentation(false),
        "Sets the color of an element's text\n\nWidely available across major browsers (Baseline \
         since 2015)\n\nSyntax: <color>\n\nMDN Reference: \
         https://developer.mozilla.org/docs/Web/CSS/Reference/Properties/color"
    );
    let markdown = color.documentation(true);
    assert!(markdown.starts_with("Sets the color of an element's text\n\n![Baseline icon]("));
    assert!(markdown.ends_with(
        " _Widely available across major browsers (Baseline since 2015)_\n\nSyntax: \
         &lt;color&gt;\n\n[MDN \
         Reference](https://developer.mozilla.org/docs/Web/CSS/Reference/Properties/color)"
    ));
    assert!(property("Color").is_none());
    assert!(at_rule("@view-transition").is_some());
    assert!(is_pseudo_element("::before") && !is_pseudo_element("::hover"));
}
