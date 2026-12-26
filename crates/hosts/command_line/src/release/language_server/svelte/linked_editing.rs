//! The tag names an editor renames together in a component's markup.

use rsvelte_svelte_editor::linked_editing;
use rsvelte_svelte_editor::markup::Markup;
use tower_lsp_server::gen_lsp_types::{LinkedEditingRanges, TextDocumentPositionParams};

use super::Svelte;
use crate::release::language_server::convert;

impl Svelte {
    pub(super) fn linked_ranges(
        &self,
        TextDocumentPositionParams {
            text_document,
            position,
        }: &TextDocumentPositionParams,
    ) -> Option<LinkedEditingRanges> {
        if !self.plugins.borrow().markup.linked_editing.enable {
            return None;
        }
        self.answer(&text_document.uri, |component, text| {
            let lines = convert::lines(text);
            let offset = lines.offset(position.line + 1, position.character)?;
            let markup = Markup::new(component, text);
            let ranges = linked_editing::ranges(&markup, text, offset)?;
            Some(LinkedEditingRanges {
                ranges: ranges.map(|span| convert::range(&lines, span)).into(),
                word_pattern: Some(linked_editing::WORD_PATTERN.to_owned()),
            })
        })
        .flatten()
    }
}
