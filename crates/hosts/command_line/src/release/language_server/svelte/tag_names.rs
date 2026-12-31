//! The highlights of a component's markup and style sheet, and the rename of an element.

use std::collections::HashMap;

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_editor::markup::Markup;
use rsvelte_svelte_editor::{highlight, stylesheet};
use tower_lsp_server::gen_lsp_types::{
    DocumentHighlight, DocumentHighlightKind, PrepareRenameResult, RenameOptions, RenameProvider,
    TextDocumentPositionParams, TextEdit, WorkspaceEdit,
};

use super::Svelte;
use crate::release::language_server::convert;

pub(super) fn capability() -> RenameProvider {
    RenameOptions {
        prepare_provider: Some(true),
        ..RenameOptions::default()
    }
    .into()
}

impl Svelte {
    /// What to highlight at `at`. Elsewhere the next server answers, as the official server's next
    /// plugin.
    pub(super) fn highlights(
        &self,
        at: &TextDocumentPositionParams,
    ) -> Option<Vec<DocumentHighlight>> {
        self.answer(&at.text_document.uri, |component, text| {
            let lines = convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            let shown = |span: Span, kind| DocumentHighlight {
                range: convert::range(&lines, span),
                kind: Some(kind),
            };
            let sheet = stylesheet::of(component, text).ok().flatten();
            let styles =
                sheet.and_then(|sheet| stylesheet::highlight::highlights(sheet, text, offset));
            if let Some(found) = styles {
                let kind = |write| {
                    if write {
                        DocumentHighlightKind::Write
                    } else {
                        DocumentHighlightKind::Read
                    }
                };
                return Some(
                    (found.iter())
                        .map(|found| shown(found.span, kind(found.write)))
                        .collect(),
                );
            }
            let words = highlight::keywords(component, text, offset).or_else(|| {
                let (start, end) =
                    highlight::tag_names(&Markup::new(component, text), text, offset)?;
                Some(std::iter::once(start).chain(end).collect())
            })?;
            Some(
                (words.into_iter())
                    .map(|word| shown(word, DocumentHighlightKind::Read))
                    .collect(),
            )
        })
        .flatten()
    }

    /// The element's name at `at`, which the editor lets a person change.
    pub(super) fn renamed_tag(
        &self,
        at: &TextDocumentPositionParams,
    ) -> Option<PrepareRenameResult> {
        self.answer(&at.text_document.uri, |component, text| {
            let lines = convert::lines(text);
            let offset = lines.offset(at.position.line + 1, at.position.character)?;
            let (start, end) = highlight::tag_names(&Markup::new(component, text), text, offset)?;
            let name = end
                .filter(|end| end.start_offset <= offset)
                .unwrap_or(start);
            Some(convert::range(&lines, name).into())
        })
        .flatten()
    }

    /// The edit that names the element at `at` `new_name`, in both of its tags.
    pub(super) fn rename_tag(
        &self,
        at: &TextDocumentPositionParams,
        new_name: &str,
    ) -> Option<WorkspaceEdit> {
        let uri = &at.text_document.uri;
        let edits: Vec<TextEdit> = self
            .answer(uri, |component, text| {
                let lines = convert::lines(text);
                let offset = lines.offset(at.position.line + 1, at.position.character)?;
                let (start, end) =
                    highlight::tag_names(&Markup::new(component, text), text, offset)?;
                let edit = |name| TextEdit {
                    range: convert::range(&lines, name),
                    new_text: new_name.to_owned(),
                };
                Some(std::iter::once(start).chain(end).map(edit).collect())
            })
            .flatten()?;
        Some(WorkspaceEdit {
            changes: Some(HashMap::from([(uri.clone(), edits)])),
            ..WorkspaceEdit::default()
        })
    }
}
