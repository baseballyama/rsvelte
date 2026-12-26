//! The end tag an editor writes after the `>` or `</` it types in a component's markup, which the
//! official server answers under its own method, outside the protocol.

use rsvelte_svelte_editor::markup::Markup;
use rsvelte_svelte_editor::tag_close;
use tower_lsp_server::gen_lsp_types::TextDocumentPositionParams;
use tower_lsp_server::jsonrpc::Result;

use super::Svelte;
use crate::release::language_server::convert;

/// The method the Svelte extension for VS Code asks after the editor types `>` or `/`.
pub(super) const METHOD: &str = "html/tag";

impl Svelte {
    /// The snippet to insert at the position, or `None` where nothing closes there.
    pub(super) fn tag_close(
        &self,
        TextDocumentPositionParams {
            text_document,
            position,
        }: TextDocumentPositionParams,
    ) -> impl Future<Output = Result<Option<String>>> + Send {
        if !self.plugins.borrow().markup.tag_complete.enable {
            return std::future::ready(Ok(None));
        }
        let snippet = self.answer(&text_document.uri, |component, text| {
            let offset = convert::lines(text).offset(position.line + 1, position.character)?;
            tag_close::completion(&Markup::new(component, text), text, offset)
        });
        std::future::ready(Ok(snippet.flatten()))
    }
}
