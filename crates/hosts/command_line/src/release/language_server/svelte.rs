//! The editor features that read a component's markup, such as folding, symbols, hover and
//! completion, on the editor's text of each open component.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rsvelte_svelte_editor::folding::{self, FoldingKind};
use rsvelte_svelte_editor::hover::{self, Contents};
use rsvelte_svelte_editor::markup::Markup;
use rsvelte_svelte_editor::stylesheet::hover::Marked;
use rsvelte_svelte_editor::{stylesheet, symbols, tags};
use rsvelte_svelte_syntax::syntax_tree::Component;
use tower_lsp_server::LanguageServer;
use tower_lsp_server::gen_lsp_types::{
    CodeActionKind, CodeActionOptions, CodeActionParams, CodeActionResponse, CompletionOptions,
    CompletionParams, CompletionResponse, Contents as HoverContents, DidChangeTextDocumentParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DocumentHighlight,
    DocumentHighlightKind, DocumentHighlightParams, DocumentSymbolParams, DocumentSymbolResponse,
    FoldingRange, FoldingRangeKind, FoldingRangeParams, Hover, HoverParams, InitializeParams,
    InitializeResult, LinkedEditingRangeParams, LinkedEditingRanges, MarkupContent, MarkupKind,
    RenameFilesParams, SelectionRange, SelectionRangeParams, ServerCapabilities,
    TextDocumentContentChangeEvent, TextDocumentPositionParams, Uri, WorkspaceEdit,
};
use tower_lsp_server::jsonrpc::Result;

mod colors;
mod compiled;
mod completion;
mod extract;
mod file_references;
mod file_rename;
mod globals;
mod ignore;
mod linked_editing;
mod outline;
mod selection;
mod snippets;
mod sveltekit_files;
mod tag_close;

pub(super) use colors::service;
use outline::{flatten, list, nest};

use super::plugins::Current;
use super::workspace;

/// The requests this server answers, on the documents [`documents`] takes.
pub(super) const METHODS: &[&str] = &[
    "textDocument/foldingRange",
    "textDocument/documentSymbol",
    "textDocument/hover",
    "textDocument/completion",
    "textDocument/codeAction",
    "textDocument/documentColor",
    "textDocument/colorPresentation",
    "textDocument/documentHighlight",
    "textDocument/selectionRange",
    "textDocument/linkedEditingRange",
    "workspace/willRenameFiles",
    tag_close::METHOD,
    compiled::METHOD,
    file_references::METHOD,
    sveltekit_files::METHOD,
    extract::METHOD,
];

/// The capabilities that tell the editor the server answers [`METHODS`].
pub(super) const CAPABILITIES: &[&str] = &[
    "foldingRangeProvider",
    "documentSymbolProvider",
    "hoverProvider",
    "completionProvider",
    "codeActionProvider",
    "colorProvider",
    "documentHighlightProvider",
    "selectionRangeProvider",
    "linkedEditingRangeProvider",
    "workspace",
];

/// Whether the server answers `method` on the document `uri`: each method on a component, and
/// completion on a script too, where `SvelteKit`'s exports complete.
pub(super) fn documents(method: &str, uri: Option<&str>) -> bool {
    uri.is_none_or(|uri| {
        super::typescript::components(uri)
            || (method == "textDocument/completion" && snippets::script(uri).is_some())
    })
}

/// Whether an editor that asks for code actions of the kinds `only`, or of any, takes `kind`.
fn asks_for(only: Option<&[CodeActionKind]>, kind: &CodeActionKind) -> bool {
    let kind = kind.to_string();
    only.is_none_or(|only| {
        only.iter().any(|only| {
            (kind.strip_prefix(&only.to_string()))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    })
}

/// The characters the official server's HTML part completes after.
const MARKUP_TRIGGERS: &[&str] = &[".", ":", "<", "\"", "=", "/"];
/// The other characters an abbreviation goes on after.
const EMMET_TRIGGERS: &[&str] = &[">", "*", "#", "$", "+", "^", "(", "[", "@", "-", "|"];

pub(in crate::release) struct Svelte {
    plugins: Current,
    /// The editor's text of each open document.
    open: Mutex<HashMap<Uri, Arc<str>>>,
    /// The editor shows symbols in the symbols they are in, rather than in a list.
    nested_symbols: AtomicBool,
    markdown_hover: AtomicBool,
    markdown_completion: AtomicBool,
    /// The editor applies edits with tab stops, as code actions give them.
    snippet_edits: AtomicBool,
    /// The workspace folders, as the editor names them.
    folders: Mutex<Vec<PathBuf>>,
    globals: globals::Globals,
}

impl Svelte {
    fn new(plugins: Current) -> Self {
        Self {
            plugins,
            open: Mutex::default(),
            nested_symbols: AtomicBool::default(),
            markdown_hover: AtomicBool::default(),
            markdown_completion: AtomicBool::default(),
            snippet_edits: AtomicBool::default(),
            folders: Mutex::default(),
            globals: globals::Globals::default(),
        }
    }

    fn edited(&self, uri: Uri, text: Option<String>) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        match text {
            Some(text) => open.insert(uri, text.into()),
            None => open.remove(&uri),
        };
    }

    /// The editor's text of `uri`, where it is open.
    fn text(&self, uri: &Uri) -> Option<Arc<str>> {
        (self.open.lock().unwrap_or_else(PoisonError::into_inner))
            .get(uri)
            .cloned()
    }

    /// Each file below the workspace folders that `wanted` takes, with the editor's text of those
    /// it has open.
    fn sources(&self, wanted: &dyn Fn(&std::path::Path) -> bool) -> Vec<workspace::Source> {
        let folders = (self.folders.lock().unwrap_or_else(PoisonError::into_inner)).clone();
        workspace::sources(&folders, &|uri| self.text(uri), wanted)
    }

    /// What `read` makes of the open component `uri`; `None` where it is not open or does not
    /// parse even loosely, until it parses again.
    fn answer<T>(&self, uri: &Uri, read: impl FnOnce(&Component, &str) -> T) -> Option<T> {
        let text = self.text(uri)?;
        // The loose tree only where the compiler's fails, as while a tag is typed.
        let component = rsvelte_svelte_syntax::parse::parse_reading_scripts_as_typescript(&text)
            .or_else(rsvelte_svelte_syntax::parse::ParseError::into_kept)
            .or_else(|_| rsvelte_svelte_syntax::parse::parse_for_editor(&text))
            .ok()?;
        Some(read(&component, &text))
    }
}

impl LanguageServer for Svelte {
    fn initialize(
        &self,
        #[expect(
            deprecated,
            reason = "a client without workspace folders sends only its root"
        )]
        InitializeParams {
            capabilities,
            root_uri,
            workspace_folders_initialize_params: listed,
            ..
        }: InitializeParams,
    ) -> impl Future<Output = Result<InitializeResult>> + Send {
        let folders = super::folders::folders(root_uri.as_ref(), listed.workspace_folders.as_ref());
        *self.folders.lock().unwrap_or_else(PoisonError::into_inner) =
            folders.into_iter().map(|folder| folder.given).collect();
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
        let snippets = (capabilities.workspace.as_ref())
            .and_then(|workspace| workspace.workspace_edit.as_ref())
            .and_then(|edit| edit.snippet_edit_support);
        self.snippet_edits
            .store(snippets == Some(true), Ordering::Relaxed);
        std::future::ready(Ok(InitializeResult {
            capabilities: ServerCapabilities {
                folding_range_provider: Some(true.into()),
                document_symbol_provider: Some(true.into()),
                hover_provider: Some(true.into()),
                color_provider: Some(true.into()),
                document_highlight_provider: Some(true.into()),
                selection_range_provider: Some(true.into()),
                linked_editing_range_provider: Some(true.into()),
                code_action_provider: Some(
                    CodeActionOptions {
                        code_action_kinds: Some(vec![
                            CodeActionKind::QuickFix,
                            CodeActionKind::RefactorRewrite,
                        ]),
                        ..CodeActionOptions::default()
                    }
                    .into(),
                ),
                workspace: Some(file_rename::capability()),
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(
                        (MARKUP_TRIGGERS.iter().chain(EMMET_TRIGGERS))
                            .map(|&c| c.to_owned())
                            .collect(),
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

    fn will_rename_files(
        &self,
        RenameFilesParams { files }: RenameFilesParams,
    ) -> impl Future<Output = Result<Option<WorkspaceEdit>>> + Send {
        std::future::ready(Ok(self.renamed(&files)))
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
            // The official server lists the markup's ranges, the style sheet's, then the code's.
            let style = stylesheet::of(component, text)
                .ok()
                .flatten()
                .map(|sheet| stylesheet::folding::folding_ranges(sheet, text));
            let ranges = folding::folding_ranges(component, text).into_iter();
            ranges
                .chain(style.into_iter().flatten())
                .chain(folding::code_folding_ranges(component, text))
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
        let plugins = self.plugins.borrow().clone();
        let symbols = self.answer(uri, |component, text| {
            let markup = if plugins.markup.document_symbols.enable {
                symbols::symbols(component, text)
            } else {
                Vec::new()
            };
            let style = stylesheet::of(component, text)
                .ok()
                .flatten()
                .filter(|_| plugins.stylesheet.document_symbols.enable)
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
            context,
            ..
        }: CompletionParams,
    ) -> impl Future<Output = Result<Option<CompletionResponse>>> + Send {
        let trigger = context.and_then(|context| context.trigger_character);
        std::future::ready(Ok(self.completion_at(&at, trigger.as_deref())))
    }

    fn code_action(
        &self,
        CodeActionParams {
            text_document,
            range,
            context,
            ..
        }: CodeActionParams,
    ) -> impl Future<Output = Result<Option<Vec<CodeActionResponse>>>> + Send {
        let only = context.only.as_deref();
        let mut actions = self.ignore_fixes(&text_document.uri, &context.diagnostics, only);
        actions.extend(
            (self.surround(&text_document.uri, range, only))
                .into_iter()
                .flatten(),
        );
        std::future::ready(Ok((!actions.is_empty()).then_some(actions)))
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
        if !self.plugins.borrow().svelte.document_highlight.enable {
            return std::future::ready(Ok(None));
        }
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
        let plugins = self.plugins.borrow().clone();
        self.answer(uri, |component, text| {
            let lines = super::convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            // The official server asks its Svelte part first, then its HTML part and its CSS part.
            let markup = (plugins.svelte.hover.enable)
                .then(|| tags::hover(component, text, offset))
                .flatten()
                .or_else(|| {
                    (plugins.markup.hover.enable)
                        .then(|| {
                            hover::hover(&Markup::new(component, text), text, offset, markdown)
                        })
                        .flatten()
                });
            let (contents, span) = if let Some(found) = markup {
                (markup_contents(found.contents), found.span)
            } else {
                let sheet = (stylesheet::of(component, text).ok().flatten())
                    .filter(|_| plugins.stylesheet.hover.enable)?;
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
            FoldingKind::Imports => FoldingRangeKind::Imports,
        }),
        collapsed_text: None,
    }
}

#[cfg(test)]
mod tests;
