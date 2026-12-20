//! The editor features that read a component's markup, such as folding, symbols, hover and
//! completion, on the editor's text of each open component.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rsvelte_kernel::source::positions::{LineIndex, Span};
use rsvelte_svelte_editor::completion::{self, Completion, Kind};
use rsvelte_svelte_editor::folding::{self, FoldingKind};
use rsvelte_svelte_editor::hover::{self, Contents};
use rsvelte_svelte_editor::markup::Markup;
use rsvelte_svelte_editor::stylesheet;
use rsvelte_svelte_editor::stylesheet::hover::Marked;
use rsvelte_svelte_editor::symbols::{self, Symbol};
use rsvelte_svelte_syntax::syntax_tree::Component;
use tower_lsp_server::LanguageServer;
use tower_lsp_server::gen_lsp_types::{
    BaseSymbolInformation, Command, CompletionItem, CompletionItemKind, CompletionList,
    CompletionOptions, CompletionParams, CompletionResponse, Contents as HoverContents,
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DocumentHighlight, DocumentHighlightKind, DocumentHighlightParams, DocumentSymbol,
    DocumentSymbolParams, DocumentSymbolResponse, Documentation, FoldingRange, FoldingRangeKind,
    FoldingRangeParams, Hover, HoverParams, InitializeParams, InitializeResult, InsertTextFormat,
    LinkedEditingRangeParams, LinkedEditingRanges, Location, MarkupContent, MarkupKind,
    SelectionRange, SelectionRangeParams, ServerCapabilities, SymbolInformation, SymbolKind,
    TextDocumentContentChangeEvent, TextDocumentPositionParams, TextEdit, Uri,
};
use tower_lsp_server::jsonrpc::Result;

mod colors;
mod linked_editing;
mod selection;
mod tag_close;

pub(super) use colors::service;

/// The requests this server answers, on components alone.
pub(super) const METHODS: &[&str] = &[
    "textDocument/foldingRange",
    "textDocument/documentSymbol",
    "textDocument/hover",
    "textDocument/completion",
    "textDocument/documentColor",
    "textDocument/colorPresentation",
    "textDocument/documentHighlight",
    "textDocument/selectionRange",
    "textDocument/linkedEditingRange",
    tag_close::METHOD,
];

/// The capabilities that tell the editor the server answers [`METHODS`].
pub(super) const CAPABILITIES: &[&str] = &[
    "foldingRangeProvider",
    "documentSymbolProvider",
    "hoverProvider",
    "completionProvider",
    "colorProvider",
    "documentHighlightProvider",
    "selectionRangeProvider",
    "linkedEditingRangeProvider",
];

/// The characters the official server's HTML part completes after.
const TRIGGER_CHARACTERS: &[&str] = &[".", ":", "<", "\"", "=", "/"];

#[derive(Default)]
pub(in crate::release) struct Svelte {
    /// The editor's text of each open document.
    open: Mutex<HashMap<Uri, Arc<str>>>,
    /// The editor shows symbols in the symbols they are in, rather than in a list.
    nested_symbols: AtomicBool,
    markdown_hover: AtomicBool,
    markdown_completion: AtomicBool,
}

impl Svelte {
    fn edited(&self, uri: Uri, text: Option<String>) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        match text {
            Some(text) => open.insert(uri, text.into()),
            None => open.remove(&uri),
        };
    }

    /// What `read` makes of the open component `uri`; `None` where it is not open or does not
    /// parse even loosely, until it parses again.
    fn answer<T>(&self, uri: &Uri, read: impl FnOnce(&Component, &str) -> T) -> Option<T> {
        let text = (self.open.lock().unwrap_or_else(PoisonError::into_inner))
            .get(uri)
            .cloned()?;
        // The loose tree only where the compiler's fails, as while a tag is typed.
        let component = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text)
            .or_else(|_| rsvelte_svelte_syntax::parse::parse_for_editor(&text))
            .ok()?;
        Some(read(&component, &text))
    }
}

impl LanguageServer for Svelte {
    fn initialize(
        &self,
        InitializeParams { capabilities, .. }: InitializeParams,
    ) -> impl Future<Output = Result<InitializeResult>> + Send {
        let text = capabilities.text_document;
        let nested = (text.as_ref().and_then(|text| text.document_symbol.as_ref()))
            .and_then(|symbols| symbols.hierarchical_document_symbol_support);
        self.nested_symbols
            .store(nested == Some(true), Ordering::Relaxed);
        let formats = (text.as_ref().and_then(|text| text.hover.as_ref()))
            .and_then(|hover| hover.content_format.as_ref());
        let markdown = formats.is_some_and(|formats| formats.contains(&MarkupKind::Markdown));
        self.markdown_hover.store(markdown, Ordering::Relaxed);
        let formats = (text.as_ref().and_then(|text| text.completion.as_ref()))
            .and_then(|completion| completion.completion_item.as_ref())
            .and_then(|item| item.documentation_format.as_ref());
        let markdown = formats.is_some_and(|formats| formats.contains(&MarkupKind::Markdown));
        self.markdown_completion.store(markdown, Ordering::Relaxed);
        std::future::ready(Ok(InitializeResult {
            capabilities: ServerCapabilities {
                folding_range_provider: Some(true.into()),
                document_symbol_provider: Some(true.into()),
                hover_provider: Some(true.into()),
                color_provider: Some(true.into()),
                document_highlight_provider: Some(true.into()),
                selection_range_provider: Some(true.into()),
                linked_editing_range_provider: Some(true.into()),
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(
                        TRIGGER_CHARACTERS.iter().map(|&c| c.to_owned()).collect(),
                    ),
                    resolve_provider: Some(true),
                    ..CompletionOptions::default()
                }),
                ..ServerCapabilities::default()
            },
            ..InitializeResult::default()
        }))
    }

    fn shutdown(&self) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }

    async fn did_open(
        &self,
        DidOpenTextDocumentParams { text_document }: DidOpenTextDocumentParams,
    ) {
        self.edited(text_document.uri, Some(text_document.text));
    }

    fn did_change(
        &self,
        DidChangeTextDocumentParams {
            text_document,
            content_changes,
        }: DidChangeTextDocumentParams,
    ) -> impl Future<Output = ()> + Send {
        // The lint takes the whole text on each change, so the editor sends it whole.
        if let Some(TextDocumentContentChangeEvent::TextDocumentContentChangeWholeDocument(
            change,
        )) = content_changes.into_iter().last()
        {
            self.edited(
                text_document.text_document_identifier.uri,
                Some(change.text),
            );
        }
        std::future::ready(())
    }

    async fn did_close(
        &self,
        DidCloseTextDocumentParams { text_document }: DidCloseTextDocumentParams,
    ) {
        self.edited(text_document.uri, None);
    }

    fn folding_range(
        &self,
        FoldingRangeParams { text_document, .. }: FoldingRangeParams,
    ) -> impl Future<Output = Result<Option<Vec<FoldingRange>>>> + Send {
        let folds = self.answer(&text_document.uri, |component, text| {
            // The official server lists the markup's ranges, then the style sheet's.
            let style = stylesheet::of(component, text)
                .ok()
                .flatten()
                .map(|sheet| stylesheet::folding::folding_ranges(sheet, text));
            let ranges = folding::folding_ranges(component, text).into_iter();
            ranges
                .chain(style.into_iter().flatten())
                .map(range)
                .collect()
        });
        std::future::ready(Ok(folds))
    }

    fn document_symbol(
        &self,
        DocumentSymbolParams { text_document, .. }: DocumentSymbolParams,
    ) -> impl Future<Output = Result<Option<DocumentSymbolResponse>>> + Send {
        let nested = self.nested_symbols.load(Ordering::Relaxed);
        let uri = &text_document.uri;
        let symbols = self.answer(uri, |component, text| {
            let markup = symbols::symbols(component, text);
            let style = stylesheet::of(component, text)
                .ok()
                .flatten()
                .map(|sheet| stylesheet::symbols::symbols(sheet, text));
            let lines = super::convert::lines(text);
            if nested {
                let mut flat = Vec::new();
                flatten(markup, &mut flat);
                flat.extend(style.into_iter().flatten());
                DocumentSymbolResponse::from(nest(&lines, flat))
            } else {
                let mut listed = Vec::new();
                list(&lines, uri, markup, None, &mut listed);
                let container = Some(stylesheet::symbols::CONTAINER);
                list(
                    &lines,
                    uri,
                    style.unwrap_or_default(),
                    container,
                    &mut listed,
                );
                DocumentSymbolResponse::from(listed)
            }
        });
        std::future::ready(Ok(symbols))
    }

    fn hover(
        &self,
        HoverParams {
            text_document_position_params: at,
            ..
        }: HoverParams,
    ) -> impl Future<Output = Result<Option<Hover>>> + Send {
        std::future::ready(Ok(self.hover_at(&at)))
    }

    fn completion(
        &self,
        CompletionParams {
            text_document_position_params: at,
            ..
        }: CompletionParams,
    ) -> impl Future<Output = Result<Option<CompletionResponse>>> + Send {
        std::future::ready(Ok(self.completion_at(&at)))
    }

    fn selection_range(
        &self,
        SelectionRangeParams {
            text_document,
            positions,
            ..
        }: SelectionRangeParams,
    ) -> impl Future<Output = Result<Option<Vec<SelectionRange>>>> + Send {
        std::future::ready(Ok(self.selection_ranges(&text_document.uri, &positions)))
    }

    fn linked_editing_range(
        &self,
        LinkedEditingRangeParams {
            text_document_position_params: at,
            ..
        }: LinkedEditingRangeParams,
    ) -> impl Future<Output = Result<Option<LinkedEditingRanges>>> + Send {
        std::future::ready(Ok(self.linked_ranges(&at)))
    }

    fn document_highlight(
        &self,
        DocumentHighlightParams {
            text_document_position_params: at,
            ..
        }: DocumentHighlightParams,
    ) -> impl Future<Output = Result<Option<Vec<DocumentHighlight>>>> + Send {
        // Outside the style sheet the next server answers, as the official server's next plugin.
        let found = self.answer(&at.text_document.uri, |component, text| {
            let lines = super::convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            let sheet = stylesheet::of(component, text).ok().flatten()?;
            let found = stylesheet::highlight::highlights(sheet, text, offset)?;
            Some(
                (found.into_iter())
                    .map(|found| DocumentHighlight {
                        range: super::convert::range(&lines, found.span),
                        kind: Some(if found.write {
                            DocumentHighlightKind::Write
                        } else {
                            DocumentHighlightKind::Read
                        }),
                    })
                    .collect(),
            )
        });
        std::future::ready(Ok(found.flatten()))
    }
}

impl Svelte {
    fn hover_at(&self, at: &TextDocumentPositionParams) -> Option<Hover> {
        let markdown = self.markdown_hover.load(Ordering::Relaxed);
        let uri = &at.text_document.uri;
        self.answer(uri, |component, text| {
            let lines = super::convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            // The official server asks its HTML part first, then its CSS part.
            let markup = hover::hover(&Markup::new(component, text), text, offset, markdown);
            let (contents, span) = if let Some(found) = markup {
                (markup_contents(found.contents), found.span)
            } else {
                let sheet = stylesheet::of(component, text).ok().flatten()?;
                let found = stylesheet::hover::hover(sheet, text, offset, markdown)?;
                (stylesheet_contents(found.contents), found.span)
            };
            Some(Hover {
                contents,
                range: Some(super::convert::range(&lines, span)),
            })
        })
        .flatten()
    }
}

const fn markup_kind(markdown: bool) -> MarkupKind {
    if markdown {
        MarkupKind::Markdown
    } else {
        MarkupKind::PlainText
    }
}

fn markup_contents(contents: Contents) -> HoverContents {
    match contents {
        Contents::Markup { markdown, value } => HoverContents::MarkupContent(MarkupContent {
            kind: markup_kind(markdown),
            value,
        }),
        // The official server answers a character reference with a bare string.
        Contents::Text(value) => HoverContents::MarkedString(value.into()),
    }
}

#[expect(
    deprecated,
    reason = "the official server answers a selector with marked strings"
)]
fn stylesheet_contents(contents: stylesheet::hover::Contents) -> HoverContents {
    use tower_lsp_server::gen_lsp_types::{MarkedString, MarkedStringWithLanguage};

    match contents {
        stylesheet::hover::Contents::Markup { markdown, value } => {
            HoverContents::MarkupContent(MarkupContent {
                kind: markup_kind(markdown),
                value,
            })
        }
        stylesheet::hover::Contents::Marked(items) => HoverContents::MarkedStringList(
            items
                .into_iter()
                .map(|item| match item {
                    Marked::Code { language, value } => MarkedString::MarkedStringWithLanguage(
                        MarkedStringWithLanguage::new(language.to_owned(), value),
                    ),
                    Marked::Text(value) => MarkedString::String(value),
                })
                .collect(),
        ),
    }
}

impl Svelte {
    fn completion_at(&self, at: &TextDocumentPositionParams) -> Option<CompletionResponse> {
        let markdown = self.markdown_completion.load(Ordering::Relaxed);
        self.answer(&at.text_document.uri, |component, text| {
            let lines = super::convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            let markup = Markup::new(component, text);
            let items = completion::completions(&markup, text, offset, markdown);
            let mut items: Vec<_> = (items.into_iter())
                .map(|item| completion_item(&lines, item))
                .collect();
            // The official server lists its HTML part's completions, then its CSS part's.
            let sheet = stylesheet::of(component, text).ok().flatten();
            let style = sheet.and_then(|sheet| {
                stylesheet::completion::completions(sheet, text, offset, markdown)
            });
            items.extend(
                (style.into_iter().flatten()).map(|item| stylesheet_completion_item(&lines, item)),
            );
            Some(CompletionResponse::from(CompletionList {
                is_incomplete: false,
                items,
                ..CompletionList::default()
            }))
        })
        .flatten()
    }
}

/// `item` as the protocol's, which needs no resolve.
fn completion_item(lines: &LineIndex, item: Completion) -> CompletionItem {
    let kind = match item.kind {
        Kind::Function => CompletionItemKind::Function,
        Kind::Property => CompletionItemKind::Property,
        Kind::Unit => CompletionItemKind::Unit,
        Kind::Value => CompletionItemKind::Value,
        Kind::Keyword => CompletionItemKind::Keyword,
    };
    let documentation = item.documentation.map(|contents| match contents {
        Contents::Markup { markdown, value } => Documentation::MarkupContent(MarkupContent {
            kind: markup_kind(markdown),
            value,
        }),
        Contents::Text(value) => Documentation::String(value),
    });
    CompletionItem {
        label: item.label,
        kind: Some(kind),
        documentation,
        sort_text: item.sort_text,
        filter_text: item.filter_text,
        insert_text_format: Some(if item.snippet {
            InsertTextFormat::Snippet
        } else {
            InsertTextFormat::PlainText
        }),
        text_edit: Some(
            TextEdit {
                range: super::convert::range(lines, item.span),
                new_text: item.new_text,
            }
            .into(),
        ),
        command: item.suggest_again.then(|| Command {
            title: "Suggest".to_owned(),
            command: "editor.action.triggerSuggest".to_owned(),
            ..Command::default()
        }),
        data: Some(super::router::COMPLETE.into()),
        ..CompletionItem::default()
    }
}

/// A style sheet's completion `item` as the protocol's.
fn stylesheet_completion_item(
    lines: &LineIndex,
    item: stylesheet::completion::Item,
) -> CompletionItem {
    use stylesheet::completion::{Documentation as Written, ItemKind};
    use tower_lsp_server::gen_lsp_types::CompletionItemTag;

    let kind = match item.kind {
        ItemKind::Function => CompletionItemKind::Function,
        ItemKind::Variable => CompletionItemKind::Variable,
        ItemKind::Property => CompletionItemKind::Property,
        ItemKind::Unit => CompletionItemKind::Unit,
        ItemKind::Value => CompletionItemKind::Value,
        ItemKind::Keyword => CompletionItemKind::Keyword,
        ItemKind::Color => CompletionItemKind::Color,
    };
    let documentation = item.documentation.map(|contents| match contents {
        Written::Markup { markdown, value } => Documentation::MarkupContent(MarkupContent {
            kind: markup_kind(markdown),
            value,
        }),
        Written::Text(value) => Documentation::String(value),
    });
    let (span, new_text) = item.edit;
    CompletionItem {
        label: item.label,
        kind: Some(kind),
        detail: item.detail,
        documentation,
        tags: item.deprecated.then(|| vec![CompletionItemTag::Deprecated]),
        sort_text: item.sort_text,
        insert_text_format: item.snippet.then_some(InsertTextFormat::Snippet),
        text_edit: Some(
            TextEdit {
                range: super::convert::range(lines, span),
                new_text,
            }
            .into(),
        ),
        command: item.retrigger.then(|| Command {
            title: "Suggest".to_owned(),
            command: "editor.action.triggerSuggest".to_owned(),
            ..Command::default()
        }),
        data: Some(super::router::COMPLETE.into()),
        ..CompletionItem::default()
    }
}

/// `symbols` and the symbols in them, each before those in it, without their children.
fn flatten(symbols: Vec<Symbol>, flat: &mut Vec<Symbol>) {
    for mut symbol in symbols {
        let children = std::mem::take(&mut symbol.children);
        flat.push(symbol);
        flatten(children, flat);
    }
}

/// `flat` with each symbol in the last one before it whose range holds it, as the official
/// server nests the symbols of all its parts.
fn nest(lines: &LineIndex, mut flat: Vec<Symbol>) -> Vec<DocumentSymbol> {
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
        let range = super::convert::range(lines, symbol.span);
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
fn list(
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
        let location = Location::new(uri.clone(), super::convert::range(lines, span));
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

/// `folded` as the protocol's range, which folds whole lines, as every editor can.
fn range(folded: folding::FoldingRange) -> FoldingRange {
    FoldingRange {
        start_line: folded.start_line,
        start_character: None,
        end_line: folded.end_line,
        end_character: None,
        kind: folded.kind.map(|kind| match kind {
            FoldingKind::Comment => FoldingRangeKind::Comment,
            FoldingKind::Region => FoldingRangeKind::Region,
        }),
        collapsed_text: None,
    }
}

#[cfg(test)]
mod tests;
