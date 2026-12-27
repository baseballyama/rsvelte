use std::path::Path;

use super::{Package, resolution};

#[test]
fn an_import_is_of_another_package_where_a_target_is_no_path() {
    for (imports, specifier, expected) in [
        (r##"{"#c":"dep/C.svelte"}"##, "#c", true),
        (r##"{"#c":"dep"}"##, "#c", true),
        (r##"{"#c":"./C.svelte","#d":"dep"}"##, "#c", false),
        (r##"{"#c/*":"dep/*"}"##, "#c/C.svelte", true),
        (
            r##"{"#c":{"svelte":{"types":"dep/C.svelte"},"default":"./C.svelte"}}"##,
            "#c",
            true,
        ),
        (r##"{"#c":{"svelte":"./C.svelte"}}"##, "#c", false),
        (r##"{"#c":[null,"dep/C.svelte"]}"##, "#c", true),
        (r##"{"#c":null}"##, "#c", false),
    ] {
        let text = format!("\u{feff}{{\"name\":\"app\",\"imports\":{imports}}}");
        let package = Package::read(Path::new("/app"), &text).expect("a package");
        assert_eq!(package.takes_from_another(specifier), expected, "{imports}");
    }
    assert!(Package::read(Path::new("/app"), r#"{"name":"app"}"#).is_none());
}

#[test]
fn a_message_names_the_specifier_and_the_file() {
    let message = "Module '#it's' was resolved to '/it's/C.svelte', but \
                   '--allowArbitraryExtensions' is not set.";
    let expected = Some(("#it's", Path::new("/it's/C.svelte")));
    assert_eq!(resolution(message), expected);
    assert_eq!(resolution("Cannot find module '#c'."), None);
}
