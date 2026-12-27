//! A component's symbols as the protocol lists them: nested in one another, or each naming the
//! one it is in.

use rsvelte_kernel::source::positions::LineIndex;
use rsvelte_svelte_editor::symbols::{self, Symbol};
use tower_lsp_server::gen_lsp_types::{
    BaseSymbolInformation, DocumentSymbol, Location, SymbolInformation, SymbolKind, Uri,
};

use crate::release::language_server::{convert, outline};

/// `symbols` and the symbols in them, each before those in it, without their children.
pub(super) fn flatten(symbols: Vec<Symbol>, flat: &mut Vec<Symbol>) {
    for mut symbol in symbols {
        let children = std::mem::take(&mut symbol.children);
        flat.push(symbol);
        flatten(children, flat);
    }
}

/// `flat` as the symbols of an outline.
pub(super) fn nest(lines: &LineIndex, flat: Vec<Symbol>) -> Vec<DocumentSymbol> {
    let symbols = flat.into_iter().map(|symbol| {
        let range = convert::range(lines, symbol.span);
        DocumentSymbol::new(
            symbol.name,
            None,
            kind(symbol.kind),
            None,
            None,
            range,
            range,
            None,
        )
    });
    outline::nest(symbols.collect())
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
        let location = Location::new(uri.clone(), convert::range(lines, span));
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
