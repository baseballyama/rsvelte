//! What the server completes in a component, as the official server's HTML and CSS parts do.

use std::sync::atomic::Ordering;

use rsvelte_kernel::source::positions::LineIndex;
use rsvelte_svelte_editor::completion::{self, Completion, Kind};
use rsvelte_svelte_editor::hover::Contents;
use rsvelte_svelte_editor::markup::Markup;
use rsvelte_svelte_editor::stylesheet;
use tower_lsp_server::gen_lsp_types::{
    Command, CompletionItem, CompletionItemKind, CompletionList, CompletionResponse, Documentation,
    InsertTextFormat, MarkupContent, TextDocumentPositionParams, TextEdit,
};

use super::{Svelte, markup_kind};
use crate::release::language_server::{convert, router};

impl Svelte {
    pub(super) fn completion_at(
        &self,
        at: &TextDocumentPositionParams,
    ) -> Option<CompletionResponse> {
        let markdown = self.markdown_completion.load(Ordering::Relaxed);
        if let Some(items) = self.script_completion(at) {
            return Some(items);
        }
        let plugins = self.plugins.borrow().clone();
        self.answer(&at.text_document.uri, |component, text| {
            let lines = convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            let items = plugins.markup.completions.enable.then(|| {
                let markup = Markup::new(component, text);
                completion::completions(&markup, text, offset, markdown)
            });
            let mut items: Vec<_> = (items.into_iter().flatten())
                .map(|item| completion_item(&lines, item))
                .collect();
            // The official server lists its HTML part's completions, then its CSS part's.
            let sheet = (stylesheet::of(component, text).ok().flatten())
                .filter(|_| plugins.stylesheet.completions.enable);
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
pub(super) fn completion_item(lines: &LineIndex, item: Completion) -> CompletionItem {
    let kind = match item.kind {
        Kind::Function => CompletionItemKind::Function,
        Kind::Property => CompletionItemKind::Property,
        Kind::Unit => CompletionItemKind::Unit,
        Kind::Value => CompletionItemKind::Value,
        Kind::Keyword => CompletionItemKind::Keyword,
        Kind::Snippet => CompletionItemKind::Snippet,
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
                range: convert::range(lines, item.span),
                new_text: item.new_text,
            }
            .into(),
        ),
        command: item.suggest_again.then(|| Command {
            title: "Suggest".to_owned(),
            command: "editor.action.triggerSuggest".to_owned(),
            ..Command::default()
        }),
        data: Some(router::COMPLETE.into()),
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
                range: convert::range(lines, span),
                new_text,
            }
            .into(),
        ),
        command: item.retrigger.then(|| Command {
            title: "Suggest".to_owned(),
            command: "editor.action.triggerSuggest".to_owned(),
            ..Command::default()
        }),
        data: Some(router::COMPLETE.into()),
        ..CompletionItem::default()
    }
}
