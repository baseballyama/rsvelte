use serde_json::{Value, json};

use super::*;

fn message(value: &Value) -> Message {
    serde_json::from_value(value.clone()).expect("a message")
}

fn json(message: &Message) -> Value {
    serde_json::to_value(message).expect("JSON")
}

fn request() -> Message {
    message(
        &json!({ "id": "ts1", "method": "workspace/configuration", "params": {
        "items": [{ "section": "js/ts" }, { "section": "typescript" }],
    } }),
    )
}

const OPENS: &str = CONFIG;

#[test]
fn without_an_editor_that_answers_the_checker_gets_only_its_tsconfig() {
    let settings = Settings::new(false);
    let Route::Checker(answer) = settings.requested(Id::String("ts1".to_owned()), request()) else {
        panic!("the checker's request goes to the editor");
    };
    assert_eq!(
        json(&answer)["result"],
        json!([{ "customConfigFileName": OPENS }, null])
    );
}

#[test]
fn the_editors_answer_reaches_the_checker_with_its_tsconfig() {
    let settings = Settings::new(true);
    let Route::Editor(asked) = settings.requested(Id::String("ts1".to_owned()), request()) else {
        panic!("the checker's request stays here");
    };
    assert_eq!(json(&asked), json(&request()));
    let answer = message(&json!({ "id": "ts1", "result": [
        { "tsdk": "x" }, { "inlayHints": { "parameterNames": { "enabled": "all" } } },
    ] }));
    assert_eq!(
        json(&settings.answered(answer))["result"],
        json!([
            { "customConfigFileName": OPENS, "tsdk": "x" },
            { "inlayHints": { "parameterNames": { "enabled": "all" } } },
        ])
    );
    // An answer to another request passes as it is.
    let other = message(&json!({ "id": "ts2", "result": null }));
    assert_eq!(json(&settings.answered(other.clone())), json(&other));
}

#[test]
fn a_change_reaches_the_checker_as_the_settings_the_editor_answers() {
    let settings = Settings::new(true);
    let change = message(&json!({
        "method": "workspace/didChangeConfiguration", "params": { "settings": null },
    }));
    let Route::Editor(asked) = settings.changed(&change) else {
        panic!("the change goes to the checker without its settings");
    };
    let asked = json(&asked);
    assert_eq!(asked["method"], "workspace/configuration");
    let sections = asked["params"]["items"].as_array().map_or(0, Vec::len);
    assert_eq!(sections, SECTIONS.len());
    let mut values = vec![Value::Null; sections];
    values[1] = json!({ "inlayHints": { "variableTypes": { "enabled": true } } });
    let answer = message(&json!({ "id": asked["id"], "result": values }));
    assert_eq!(
        json(&settings.answered(answer))["params"],
        json!({ "settings": {
            "js/ts": { "customConfigFileName": OPENS },
            "typescript": { "inlayHints": { "variableTypes": { "enabled": true } } },
            "javascript": null,
            "editor": null,
        } })
    );
}

#[test]
fn a_change_that_carries_its_settings_keeps_the_tsconfig() {
    let settings = Settings::new(false);
    let change = message(&json!({
        "method": "workspace/didChangeConfiguration",
        "params": { "settings": { "typescript": { "x": 1 }, "js/ts": { "y": 2 } } },
    }));
    let Route::Checker(change) = settings.changed(&change) else {
        panic!("the change goes to the editor");
    };
    assert_eq!(
        json(&change)["params"],
        json!({ "settings": {
            "typescript": { "x": 1 },
            "js/ts": { "customConfigFileName": OPENS, "y": 2 },
        } })
    );
}
