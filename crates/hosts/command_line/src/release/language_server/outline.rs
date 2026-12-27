//! The outline of a component, whose symbols come from several servers.

use serde_json::value::RawValue;
use tower_lsp_server::gen_lsp_types::{DocumentSymbol, Position, Range};

/// `flat` with each symbol in the last one before it whose range holds it, as the official
/// server nests the symbols of all its parts.
pub(super) fn nest(mut flat: Vec<DocumentSymbol>) -> Vec<DocumentSymbol> {
    flat.sort_by_key(|symbol| {
        let Range { start, end } = symbol.range;
        (key(start), std::cmp::Reverse(key(end)))
    });
    nested_in(&mut flat.into_iter().peekable(), None)
}

fn nested_in(
    flat: &mut std::iter::Peekable<std::vec::IntoIter<DocumentSymbol>>,
    parent: Option<Range>,
) -> Vec<DocumentSymbol> {
    let mut nested = Vec::new();
    while let Some(mut symbol) = flat.next_if(|symbol| {
        parent.is_none_or(|parent| {
            key(parent.start) <= key(symbol.range.start) && key(symbol.range.end) <= key(parent.end)
        })
    }) {
        symbol.children = Some(nested_in(flat, Some(symbol.range)));
        nested.push(symbol);
    }
    nested
}

const fn key(position: Position) -> (u32, u32) {
    (position.line, position.character)
}

/// The symbols of `items` and those in them, [nested](nest) together; `None` where an item is no
/// symbol that nests, as for an editor that takes only a list.
pub(super) fn nested(items: &[Box<RawValue>]) -> Option<Box<RawValue>> {
    let mut flat = Vec::new();
    for item in items {
        flatten(serde_json::from_str(item.get()).ok()?, &mut flat);
    }
    serde_json::value::to_raw_value(&nest(flat)).ok()
}

fn flatten(mut symbol: DocumentSymbol, flat: &mut Vec<DocumentSymbol>) {
    let children = symbol.children.take();
    flat.push(symbol);
    for child in children.into_iter().flatten() {
        flatten(child, flat);
    }
}
