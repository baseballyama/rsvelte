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
    // Read at run time: the table passes the size Clippy lets `include_str!` embed.
    let data = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/stylesheet/facts/vendor/data.rs"
    ))
    .expect("the vendored table");
    let header = data.lines().next().expect("a header");
    assert_eq!(
        header
            .strip_prefix("// svelte-language-server ")
            .and_then(|rest| rest.split(',').next()),
        Some(pinned),
        "{header}: the oracle installs svelte-language-server {pinned}; run `node \
         tools/oracle/oracle.ts stylesheet-data`"
    );
}

/// Each order lists every entry once, by name.
#[test]
fn orders_sort_every_entry() {
    fn sorted(order: &[u16], names: &[&str]) -> bool {
        let mut seen: Vec<u16> = order.to_vec();
        seen.sort_unstable();
        let all = seen.iter().copied().eq(0..names.len() as u16);
        let by_name = (order.windows(2))
            .all(|pair| names[usize::from(pair[0])] < names[usize::from(pair[1])]);
        all && by_name
    }
    let names = |entries: &[Entry]| entries.iter().map(Entry::name).collect::<Vec<_>>();
    let properties: Vec<_> = data::PROPERTIES.iter().map(|p| p.entry.name()).collect();
    assert!(sorted(data::PROPERTY_ORDER, &properties));
    assert!(sorted(data::AT_RULE_ORDER, &names(data::AT_RULES)));
    assert!(sorted(
        data::PSEUDO_ELEMENT_ORDER,
        &names(data::PSEUDO_ELEMENTS)
    ));
}

/// The description, the browsers' support, the syntax and the references, markdown's syntax
/// escaped where it is shown.
#[test]
fn documents_a_property_as_the_language_service_does() {
    let color = &property("color").expect("color is described").entry;
    assert_eq!(
        color.documentation(false).as_deref(),
        "Sets the color of an element's text\n\nWidely available across major browsers (Baseline \
         since 2015)\n\nSyntax: <color>\n\nMDN Reference: \
         https://developer.mozilla.org/docs/Web/CSS/Reference/Properties/color"
            .into()
    );
    let markdown = color.documentation(true).expect("a description");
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
