use super::*;

#[test]
fn a_range_reads_as_its_first_version() {
    assert_eq!(coerced("^2.16.0"), Some((2, 16)));
    assert_eq!(coerced(">=2.5 <3"), Some((2, 5)));
    assert_eq!(coerced("2"), Some((2, 0)));
    assert_eq!(coerced("workspace:*"), None);
}

#[test]
fn the_nearer_config_and_the_kit_that_package_json_names_decide_the_project() {
    let root = std::env::temp_dir().join(format!("rsvelte-sveltekit-files-{}", std::process::id()));
    let routes = root.join("app/src/routes");
    std::fs::create_dir_all(&routes).expect("folders");
    std::fs::write(root.join("jsconfig.json"), "{}").expect("jsconfig");
    std::fs::write(root.join("app/tsconfig.json"), "{}").expect("tsconfig");
    std::fs::write(
        root.join("app/package.json"),
        r#"{ "devDependencies": { "@sveltejs/kit": "^2.13.0" } }"#,
    )
    .expect("package.json");
    let found = project(&routes);
    std::fs::remove_dir_all(&root).expect("removed");
    assert_eq!(
        found,
        Project {
            language: Language::TypeScriptWithSatisfies,
            kit: (2, 13),
        }
    );
}
