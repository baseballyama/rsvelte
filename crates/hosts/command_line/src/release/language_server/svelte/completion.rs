//! What the server completes in a component, as the official server's HTML and CSS parts do.

use std::sync::atomic::Ordering;

use rsvelte_emmet::Completion as Expansion;
use rsvelte_kernel::source::positions::{LineIndex, Span};
use rsvelte_markup_emmet::Random;
use rsvelte_svelte_editor::completion::{self, Completion, Kind};
use rsvelte_svelte_editor::hover::Contents;
use rsvelte_svelte_editor::markup::Markup;
use rsvelte_svelte_editor::{emmet, stylesheet, tags};
use tower_lsp_server::gen_lsp_types::{
    Command, CompletionItem, CompletionItemKind, CompletionList, CompletionResponse, Documentation,
    InsertTextFormat, MarkupContent, TextDocumentPositionParams, TextEdit,
};

use super::{MARKUP_TRIGGERS, Svelte, markup_kind, snippets};
use crate::release::language_server::{convert, router};

/// The characters the official server's CSS part completes after.
const STYLESHEET_TRIGGERS: &[&str] = &[".", ":", "-", "/"];

impl Svelte {
    /// What to complete at `at`, asked for after the character `trigger` or without one.
    pub(super) fn completion_at(
        &self,
        at: &TextDocumentPositionParams,
        trigger: Option<&str>,
    ) -> Option<CompletionResponse> {
        let markdown = self.markdown_completion.load(Ordering::Relaxed);
        let completes =
            |triggers: &[&str]| trigger.is_none_or(|trigger| triggers.contains(&trigger));
        if snippets::script(at.text_document.uri.as_str()).is_some() {
            return self
                .script_completion(at)
                .filter(|_| completes(MARKUP_TRIGGERS));
        }
        let plugins = self.plugins.borrow().clone();
        self.answer(&at.text_document.uri, |component, text| {
            let lines = convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            let switches = plugins.markup.completions;
            let markup = switches.enable.then(|| Markup::new(component, text));
            let mut items = Vec::new();
            // The official server lists its Svelte part's completions first.
            if plugins.svelte.completions.enable {
                let offered = tags::completions(component, text, offset);
                items.extend((offered.into_iter()).map(|item| completion_item(&lines, item)));
            }
            if let Some(markup) = (markup.as_ref()).filter(|_| completes(MARKUP_TRIGGERS)) {
                let offered = completion::completions(markup, text, offset, markdown);
                items.extend((offered.into_iter()).map(|item| completion_item(&lines, item)));
            }
            let settings = (plugins.emmet.markup.as_ref()).filter(|_| switches.emmet);
            // TypeScript names the components only once a name is typed, so an editor asks again.
            let mut is_incomplete =
                (markup.as_ref()).is_some_and(|markup| markup.starts_tag(offset));
            if let (Some(markup), Some(settings)) = (&markup, settings) {
                // The same place always gets the same filler text.
                let mut random = Random::new(offset);
                let expanded = emmet::expansions(markup, text, offset, settings, &mut random);
                // Each character typed gives another abbreviation.
                is_incomplete |= !expanded.is_empty();
                items.extend((expanded.into_iter()).map(|(span, item)| {
                    expansion_item(&lines, span, item, plugins.emmet.as_snippets)
                }));
            }
            // The official server lists its HTML part's completions, then its CSS part's.
            let switches = plugins.stylesheet.completions;
            let source = stylesheet::Source::of(component, text).filter(|_| switches.enable);
            let offered = source.and_then(|source| {
                let content = source.content;
                let globals = if content.start_offset <= offset && offset <= content.end_offset {
                    self.globals(&plugins.stylesheet.globals)
                } else {
                    Vec::new()
                };
                let found =
                    stylesheet::completion::completions(source, text, offset, markdown, &globals)?;
                Some((source, found))
            });
            if let Some((source, found)) = offered {
                if completes(STYLESHEET_TRIGGERS) {
                    items.extend(
                        (found.items.into_iter())
                            .map(|item| stylesheet_completion_item(&lines, item)),
                    );
                }
                let settings =
                    (plugins.emmet.stylesheet(source.language)).filter(|_| switches.emmet);
                if let (Some(place), Some(settings)) = (found.place, settings) {
                    let expanded =
                        stylesheet::emmet::expansions(source, text, offset, place, settings);
                    is_incomplete |= !expanded.is_empty();
                    items.extend((expanded.into_iter()).map(|(span, item)| {
                        expansion_item(&lines, span, item, plugins.emmet.as_snippets)
                    }));
                }
            }
            Some(CompletionResponse::from(CompletionList {
                is_incomplete,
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
        Kind::Event => CompletionItemKind::Event,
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
        preselect: item.preselect.then_some(true),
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

/// An abbreviation's expansion `item`, which replaces `span`, as the protocol's.
fn expansion_item(
    lines: &LineIndex,
    span: Span,
    item: Expansion,
    as_snippet: bool,
) -> CompletionItem {
    CompletionItem {
        label: item.label,
        kind: as_snippet.then_some(CompletionItemKind::Snippet),
        detail: Some("Emmet Abbreviation".to_owned()),
        documentation: Some(Documentation::String(item.documentation)),
        sort_text: item.sort_text,
        filter_text: item.filter_text,
        insert_text_format: Some(InsertTextFormat::Snippet),
        text_edit: Some(
            TextEdit {
                range: convert::range(lines, span),
                new_text: item.snippet,
            }
            .into(),
        ),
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
