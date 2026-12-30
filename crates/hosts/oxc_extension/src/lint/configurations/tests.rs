use std::path::Path;
use std::sync::Arc;

use oxc_linter::{AllowWarnDeny, EnabledHostRule, HostFile};
use serde_json::{Value, json};

use super::{Configurations, LIMIT};

const NO_RAW_MARKUP: EnabledHostRule<'static> = EnabledHostRule {
    plugin: "svelte",
    name: "no-at-html-tags",
    severity: AllowWarnDeny::Deny,
    options: &[],
};

fn file<'c>(path: &'c str, rules: &'c [EnabledHostRule<'c>]) -> HostFile<'c> {
    HostFile {
        path: Path::new(path),
        source_text: path,
        rules,
        settings: None,
        env: vec!["browser"],
        globals: vec![("one", Some(true))],
        report_unused_directives: None,
    }
}

#[test]
fn files_with_the_same_values_share_a_configuration() {
    let configurations = Configurations::default();
    let a = configurations.of(&file("a.svelte", &[NO_RAW_MARKUP]));
    let b = configurations.of(&file("b.svelte", &[NO_RAW_MARKUP]));
    assert!(Arc::ptr_eq(&a, &b));
}

#[test]
fn a_file_with_another_value_has_its_own_configuration() {
    let options = [json!({ "argsIgnorePattern": "^_" })];
    let unused = EnabledHostRule {
        plugin: "eslint",
        name: "no-unused-vars",
        severity: AllowWarnDeny::Warn,
        options: &[],
    };
    let rules = [
        vec![],
        vec![NO_RAW_MARKUP],
        vec![EnabledHostRule {
            severity: AllowWarnDeny::Warn,
            ..NO_RAW_MARKUP
        }],
        vec![unused],
        vec![EnabledHostRule {
            options: &options,
            ..unused
        }],
    ];
    let Value::Object(settings) = json!({ "svelte": { "ignoreWarnings": ["x"] } }) else {
        unreachable!("the literal is an object")
    };
    let mut files: Vec<_> = rules.iter().map(|rules| file("a.svelte", rules)).collect();
    let base = || file("a.svelte", &rules[1]);
    files.extend([
        HostFile {
            settings: Some(&settings),
            ..base()
        },
        HostFile {
            env: vec!["node"],
            ..base()
        },
        HostFile {
            globals: vec![("one", None)],
            ..base()
        },
        HostFile {
            globals: vec![("two", Some(true))],
            ..base()
        },
        HostFile {
            report_unused_directives: Some(AllowWarnDeny::Warn),
            ..base()
        },
    ]);
    let configurations = Configurations::default();
    let built: Vec<_> = files.iter().map(|file| configurations.of(file)).collect();
    for (i, a) in built.iter().enumerate() {
        for b in &built[..i] {
            assert!(!Arc::ptr_eq(a, b), "file {i} shares another's");
        }
        assert!(Arc::ptr_eq(a, &configurations.of(&files[i])));
    }
}

#[test]
fn the_number_of_configurations_kept_is_bounded() {
    let configurations = Configurations::default();
    for i in 0..=LIMIT {
        let name = format!("global{i}");
        configurations.of(&HostFile {
            globals: vec![(&name, None)],
            ..file("a.svelte", &[NO_RAW_MARKUP])
        });
    }
    assert_eq!(configurations.0.read().unwrap().len(), 1);
}
