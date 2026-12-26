use serde_json::json;

use super::{Level, Plugins, feed};
use crate::release::language_server::rpc::Message;

fn message(value: &serde_json::Value) -> Message {
    serde_json::from_value(value.clone()).expect("a message")
}

fn read(settings: &serde_json::Value) -> Plugins {
    let section = serde_json::value::to_raw_value(settings).expect("JSON");
    Plugins::read(&section).expect("settings")
}

#[test]
fn a_part_that_is_off_turns_off_each_of_its_features_and_no_other_part() {
    let plugins = read(&json!({ "css": { "enable": false, "hover": { "enable": true } } }));
    assert!(!plugins.stylesheet.hover.enable);
    assert!(!plugins.stylesheet.completions.enable);
    assert!(plugins.markup.hover.enable);
}

#[test]
fn a_feature_that_is_off_leaves_the_rest_of_its_part_on() {
    let plugins = read(&json!({ "typescript": { "semanticTokens": { "enable": false } } }));
    assert!(!plugins.checker_answers("textDocument/semanticTokens/full"));
    assert!(plugins.checker_answers("textDocument/hover"));
    assert!(plugins.checker_answers("textDocument/definition"));
}

#[test]
fn a_warning_level_it_does_not_know_leaves_the_warning() {
    let plugins = read(&json!({ "svelte": { "compilerWarnings": { "a": "ignore", "b": "x" } } }));
    assert_eq!(plugins.svelte.compiler_warnings["a"], Level::Ignore);
    assert_eq!(plugins.svelte.compiler_warnings["b"], Level::Warning);
}

#[test]
fn settings_given_unasked_are_read_and_others_leave_them() {
    let (mut feed, current) = feed();
    feed.initialize(&message(
        &json!({ "id": 1, "method": "initialize", "params": {
        "capabilities": {},
        "initializationOptions": { "configuration": { "svelte": { "plugin": {
            "html": { "enable": false },
        } } } },
    } }),
    ));
    assert!(!current.borrow().markup.hover.enable);
    // Without the capabilities, the editor is asked nothing.
    assert!(feed.question().is_none() && feed.registration().is_none());
    let change = |settings| {
        message(&json!({ "method": "workspace/didChangeConfiguration",
                         "params": { "settings": settings } }))
    };
    feed.given(&change(json!({ "typescript": {} })));
    assert!(!current.borrow().markup.hover.enable);
    feed.given(&change(json!({ "svelte": { "plugin": {} } })));
    assert!(current.borrow().markup.hover.enable);
}

#[test]
fn an_editor_that_answers_with_no_settings_keeps_those_it_started_with() {
    let (mut feed, current) = feed();
    feed.initialize(&message(
        &json!({ "id": 1, "method": "initialize", "params": {
        "capabilities": { "workspace": { "configuration": true } },
        "initializationOptions": { "configuration": { "svelte": { "plugin": {
            "css": { "enable": false },
        } } } },
    } }),
    ));
    let answer = |section| message(&json!({ "id": 2, "result": [section] }));
    feed.answered(&answer(json!(null)));
    assert!(!current.borrow().stylesheet.hover.enable);
    feed.answered(&answer(json!({})));
    assert!(current.borrow().stylesheet.hover.enable);
    feed.answered(&answer(json!(null)));
    assert!(!current.borrow().stylesheet.hover.enable);
}
