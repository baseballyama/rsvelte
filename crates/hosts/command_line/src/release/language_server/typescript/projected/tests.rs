use serde_json::{Value, json};

use super::Projected;
use crate::release::language_server::rpc::{Id, Message};

/// What the editor gets for `result`, the checker's answer to a request of `method`.
fn shown(method: &str, result: &Value) -> Value {
    let raw = |value: &Value| serde_json::value::to_raw_value(value).ok();
    let mut request = Message::notification(method, None);
    request.id = Some(Id::Number(1));
    let projected = Projected::default();
    projected.ask(&request);
    let answer = projected.answered(Message::answer(Id::Number(1), raw(result)));
    let result = answer.result.expect("a result");
    serde_json::from_str(result.get()).expect("JSON")
}

#[test]
fn completions_name_no_helper_and_a_component_by_its_name() {
    let data = json!({ "name": "Button__SvelteComponent_", "source": "./Button.svelte" });
    let items = json!([
        { "label": "mine" },
        { "label": "$$render" },
        { "label": "__rsvelte_each" },
        { "label": "SvelteStore" },
        { "label": "App__SvelteComponent_", "data": { "name": "App__SvelteComponent_" } },
        { "label": "Button__SvelteComponent_", "data": data },
    ]);
    let kept = json!([{ "label": "mine" }, { "label": "Button", "data": data }]);
    assert_eq!(shown("textDocument/completion", &items), kept);
    assert_eq!(
        shown(
            "textDocument/completion",
            &json!({ "isIncomplete": true, "items": items })
        ),
        json!({ "isIncomplete": true, "items": kept }),
    );
}

#[test]
fn a_component_in_scope_is_not_offered_for_import_again() {
    let import =
        |label: &str, source: &str| json!({ "label": label, "data": { "source": source } });
    let list = |items: Value| json!({ "isIncomplete": false, "items": items });
    let imported = json!({ "label": "Button" });
    let other = import("Card__SvelteComponent_", "./Card.svelte");
    let script = import("Button", "./button");
    let again = import("Button__SvelteComponent_", "./Button.svelte");
    assert_eq!(
        shown(
            "textDocument/completion",
            &list(json!([imported, again, other, script]))
        ),
        list(json!([imported, import("Card", "./Card.svelte"), script])),
    );
}

#[test]
fn a_hint_for_a_parameter_of_a_helper_is_not_shown() {
    let hint = |file: &str| {
        json!({ "position": { "line": 0, "character": 0 },
                "label": [{ "value": "n", "location": { "uri": file } }, { "value": ":" }] })
    };
    let cache = "file:///a/node_modules/.cache/rsvelte/content-mapper/environment.d.ts";
    let typed = json!({ "position": { "line": 1, "character": 0 }, "label": ": number" });
    let hints = json!([hint(cache), hint("file:///a/math.ts"), typed]);
    assert_eq!(
        shown("textDocument/inlayHint", &hints),
        json!([hint("file:///a/math.ts"), typed]),
    );
}

#[test]
fn a_call_in_the_markup_is_the_components() {
    let call = |name: &str, file: &str, kind: u32| {
        json!([{ "from": { "name": name, "uri": format!("file:///a/{file}"), "kind": kind },
                 "fromRanges": [] }])
    };
    let calls = |given: &Value| shown("callHierarchy/incomingCalls", given);
    assert_eq!(
        calls(&call("$$render", "My%20App.svelte", 12)),
        call("My App.svelte", "My%20App.svelte", 2),
    );
    let script = call("$$render", "a.ts", 12);
    assert_eq!(calls(&script), script);
}

#[test]
fn a_hover_names_a_component_by_its_name() {
    let hover = json!({ "contents": { "value": "(alias) const Button__SvelteComponent_: C" } });
    assert_eq!(
        shown("textDocument/hover", &hover),
        json!({ "contents": { "value": "(alias) const Button: C" } }),
    );
}
