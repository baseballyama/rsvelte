use std::fmt::Write as _;

use rsvelte_kernel::source::positions::Span;

use super::parse;
use crate::language_service::scanner::Dialect;
use crate::language_service::tree::{NodeType, Tree};

/// Each sheet's nodes and parse errors as `vscode-css-languageservice` 6.3.10 builds and marks
/// them, with UTF-8 offsets; `lang` names the parser, CSS where it is missing.
const CASES: &str = include_str!("cases.json");

fn dumped(tree: &Tree) -> String {
    let mut out = String::new();
    let mut stack = vec![(Tree::ROOT, 0)];
    while let Some((id, depth)) = stack.pop() {
        let node = tree.get(id);
        let name = match node.kind {
            NodeType::Undefined if node.is_list => "List".to_owned(),
            NodeType::UriLiteral => "URILiteral".to_owned(),
            kind => format!("{kind:?}"),
        };
        let span = if node.offset == -1 && node.length == -1 {
            "-".to_owned()
        } else {
            format!("{}..{}", node.offset, node.end())
        };
        _ = writeln!(out, "{}{name} {span}", "  ".repeat(depth));
        stack.extend(node.children.iter().rev().map(|&child| (child, depth + 1)));
    }
    out
}

fn errors(tree: &Tree) -> Vec<String> {
    (tree.parse_errors().iter())
        .map(|marker| {
            let span = marker.span;
            let (id, message) = (marker.error.id(), marker.error.message());
            format!("{}..{} {id} {message}", span.start_offset, span.end_offset)
        })
        .collect()
}

#[test]
fn builds_the_nodes_and_marks_the_errors_of_the_language_service() {
    let cases: serde_json::Value = serde_json::from_str(CASES).expect("JSON");
    let mut wrong = Vec::new();
    for case in cases.as_array().expect("cases") {
        let sheet = case["sheet"].as_str().expect("sheet");
        let dialect = match case["lang"].as_str() {
            Some("scss") => Dialect::Scss,
            Some("less") => Dialect::Less,
            _ => Dialect::Standard,
        };
        let tree = parse(sheet, Span::new(0, sheet.len() as u32), dialect);
        let expected: Vec<&str> = (case["errors"].as_array().expect("errors").iter())
            .map(|error| error.as_str().expect("error"))
            .collect();
        let found = errors(&tree);
        if found != expected {
            wrong.push(format!(
                "{dialect:?} {sheet:?}\n  expected {expected:?}\n  found    {found:?}"
            ));
        }
        let (expected, found) = (case["tree"].as_str().expect("tree"), dumped(&tree));
        if found != expected {
            wrong.push(format!(
                "{dialect:?} {sheet:?}\n  expected\n{expected}  found\n{found}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
