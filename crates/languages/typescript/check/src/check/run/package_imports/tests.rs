use std::path::Path;

use super::{Package, Target, resolution};

#[test]
fn an_import_names_a_package_where_a_target_is_no_path() {
    for (imports, expected) in [
        (r#""dep/C.svelte""#, true),
        (r#""dep""#, true),
        (r#""./C.svelte""#, false),
        (r#""../C.svelte""#, false),
        (
            r#"{"svelte":{"types":"dep/C.svelte"},"default":"./C.svelte"}"#,
            true,
        ),
        (r#"{"svelte":"./C.svelte"}"#, false),
        (r#"[null,"dep/C.svelte"]"#, true),
        ("null", false),
        ("1", false),
    ] {
        let text = format!(r##"{{"name":"app","imports":{{"#c":{imports}}}}}"##);
        let package: Package = serde_json::from_str(&text).expect("a package");
        assert_eq!(
            package.imports.values().any(Target::is_a_package),
            expected,
            "{imports}"
        );
    }
}

#[test]
fn a_message_names_the_specifier_and_the_file() {
    let expected = Some(("#it's", Path::new("/it's/C.svelte")));
    let option = "Module '#it's' was resolved to '/it's/C.svelte', but \
                  '--allowArbitraryExtensions' is not set.";
    let untyped = "Could not find a declaration file for module '#it's'. '/it's/C.svelte' \
                   implicitly has an 'any' type.";
    assert_eq!(resolution(6263, option), expected);
    assert_eq!(resolution(7016, untyped), expected);
    assert_eq!(resolution(2307, option), None);
}
