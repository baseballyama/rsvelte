//! A component's symbols as the protocol lists them: nested in one another, or each naming the
//! one it is in.

use rsvelte_kernel::source::positions::{LineIndex, Span};
use rsvelte_svelte_editor::symbols::{self, Symbol};
use tower_lsp_server::gen_lsp_types::{
    BaseSymbolInformation, DocumentSymbol, Location, SymbolInformation, SymbolKind, Uri,
};

/// `symbols` and the symbols in them, each before those in it, without their children.
pub(super) fn flatten(symbols: Vec<Symbol>, flat: &mut Vec<Symbol>) {
    for mut symbol in symbols {
        let children = std::mem::take(&mut symbol.children);
        flat.push(symbol);
        flatten(children, flat);
    }
}

/// `flat` with each symbol in the last one before it whose range holds it, as the official
/// server nests the symbols of all its parts.
pub(super) fn nest(lines: &LineIndex, mut flat: Vec<Symbol>) -> Vec<DocumentSymbol> {
    flat.sort_by_key(|symbol| {
        (
            symbol.span.start_offset,
            std::cmp::Reverse(symbol.span.end_offset),
        )
    });
    let mut flat = flat.into_iter().peekable();
    nested_in(lines, &mut flat, None)
}

fn nested_in(
    lines: &LineIndex,
    flat: &mut std::iter::Peekable<std::vec::IntoIter<Symbol>>,
    parent: Option<Span>,
) -> Vec<DocumentSymbol> {
    let mut nested = Vec::new();
    while let Some(symbol) = flat.next_if(|symbol| {
        parent.is_none_or(|parent| {
            parent.start_offset <= symbol.span.start_offset
                && symbol.span.end_offset <= parent.end_offset
        })
    }) {
        let range = crate::release::language_server::convert::range(lines, symbol.span);
        let children = nested_in(lines, flat, Some(symbol.span));
        nested.push(DocumentSymbol::new(
            symbol.name,
            None,
            kind(symbol.kind),
            None,
            None,
            range,
            range,
            Some(children),
        ));
    }
    nested
}

const fn kind(kind: symbols::SymbolKind) -> SymbolKind {
    match kind {
        symbols::SymbolKind::Field => SymbolKind::Field,
        symbols::SymbolKind::Class => SymbolKind::Class,
        symbols::SymbolKind::Module => SymbolKind::Module,
    }
}

/// `symbols` and the symbols in them, each after the one it is in, which names it.
pub(super) fn list(
    lines: &LineIndex,
    uri: &Uri,
    symbols: Vec<Symbol>,
    container: Option<&str>,
    listed: &mut Vec<SymbolInformation>,
) {
    for Symbol {
        name,
        kind: symbol_kind,
        span,
        children,
    } in symbols
    {
        let location = Location::new(
            uri.clone(),
            crate::release::language_server::convert::range(lines, span),
        );
        let base = BaseSymbolInformation::new(
            name.clone(),
            kind(symbol_kind),
            None,
            Some(container.unwrap_or_default().to_owned()),
        );
        listed.push(SymbolInformation::new(None, location, base));
        list(lines, uri, children, Some(&name), listed);
    }
}
