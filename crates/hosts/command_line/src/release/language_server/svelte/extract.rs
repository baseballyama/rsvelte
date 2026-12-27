//! "Extract Component" on a selection of a component's markup, answered under a method outside
//! the protocol with the edit that makes the new component.

use oxc_language_server::uri_utils::{file_path_to_uri, uri_to_file_path};
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_editor::extract;
use serde::Deserialize;
use tower_lsp_server::gen_lsp_types::{
    CreateFile, CreateFileOptions, DocumentChange, OptionalVersionedTextDocumentIdentifier,
    Position, Range, TextDocumentEdit, TextDocumentIdentifier, TextEdit, Uri, WorkspaceEdit,
};
use tower_lsp_server::jsonrpc::Result;

use super::Svelte;
use crate::release::language_server::convert;

/// The method the rsvelte extension asks to extract a component.
pub(super) const METHOD: &str = "$/extractComponent";

/// The component, the selection, and the new component's name or path.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Asked {
    uri: Uri,
    range: Range,
    file_path: String,
}

impl Svelte {
    /// The edit that moves the selection of `asked` to a new component; `None` where the
    /// component is not open or the selection is not markup between words.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a method outside the protocol gets its parameters owned"
    )]
    pub(super) fn extract_component(
        &self,
        asked: Asked,
    ) -> impl Future<Output = Result<Option<WorkspaceEdit>>> + Send {
        let edit = self.answer(&asked.uri, |component, text| {
            let lines = convert::lines(text);
            let at = |position: Position| lines.offset(position.line + 1, position.character);
            let selection = Span::new(at(asked.range.start)?, at(asked.range.end)?);
            let folder = uri_to_file_path(&asked.uri)?.parent()?.to_path_buf();
            let start_tag = (self.plugins.borrow().svelte.default_script_language).start_tag();
            let extraction = extract::extract(
                component,
                text,
                &folder,
                selection,
                &asked.file_path,
                start_tag,
            )?;
            let created = file_path_to_uri(&extraction.file)?;
            let import =
                convert::range(&lines, Span::new(extraction.import.0, extraction.import.0));
            let document = |uri: Uri, edits: Vec<TextEdit>| {
                DocumentChange::TextDocumentEdit(TextDocumentEdit {
                    text_document: OptionalVersionedTextDocumentIdentifier {
                        version: None,
                        text_document_identifier: TextDocumentIdentifier { uri },
                    },
                    edits: edits.into_iter().map(Into::into).collect(),
                })
            };
            let start = Position::new(0, 0);
            Some(WorkspaceEdit {
                document_changes: Some(vec![
                    document(
                        asked.uri.clone(),
                        vec![
                            TextEdit::new(asked.range, extraction.element),
                            TextEdit::new(import, extraction.import.1),
                        ],
                    ),
                    DocumentChange::CreateFile(CreateFile {
                        uri: created.clone(),
                        options: Some(CreateFileOptions {
                            overwrite: Some(true),
                            ignore_if_exists: None,
                        }),
                        annotation_id: None,
                    }),
                    document(
                        created,
                        vec![TextEdit::new(Range::new(start, start), extraction.text)],
                    ),
                ]),
                ..WorkspaceEdit::default()
            })
        });
        std::future::ready(Ok(edit.flatten()))
    }
}
