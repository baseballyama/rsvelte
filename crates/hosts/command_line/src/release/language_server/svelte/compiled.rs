//! The JavaScript an open component compiles to, which the official server answers under its own
//! method, outside the protocol, for the editor to show beside the component.

use oxc_language_server::uri_utils::uri_to_file_path;
use rsvelte_svelte_compile::CompileOptions;
use serde::Serialize;
use serde_json::value::RawValue;
use tower_lsp_server::gen_lsp_types::Uri;
use tower_lsp_server::jsonrpc::Result;

use super::Svelte;

/// The method the Svelte extension for VS Code asks to show a component's compiled code.
pub(super) const METHOD: &str = "$/getCompiledCode";

/// What the official server answers: the JavaScript and the scoped style sheet, each with its
/// source map where the compiler writes one.
#[derive(Serialize)]
pub(super) struct Compiled {
    #[serde(rename = "js")]
    javascript: Output,
    #[serde(rename = "css")]
    stylesheet: Option<Output>,
}

#[derive(Serialize)]
struct Output {
    code: String,
    map: Option<Box<RawValue>>,
}

impl Svelte {
    /// What the open component `uri` compiles to for the browser; `None` where it is not open or
    /// does not compile.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a method outside the protocol gets its parameters owned"
    )]
    pub(super) fn compiled(
        &self,
        uri: Uri,
    ) -> impl Future<Output = Result<Option<Compiled>>> + Send {
        let text = self.text(&uri);
        let compiled = text.and_then(|text| {
            let options = CompileOptions {
                filename: uri_to_file_path(&uri)?.to_string_lossy().into_owned(),
                ..CompileOptions::default()
            };
            let result = rsvelte_svelte_compile::compile(&text, &options).ok()?;
            Some(Compiled {
                javascript: Output {
                    code: result.js.code,
                    map: RawValue::from_string(result.js.map).ok(),
                },
                stylesheet: result.css.map(|stylesheet| Output {
                    code: stylesheet.code,
                    map: RawValue::from_string(stylesheet.map).ok(),
                }),
            })
        });
        std::future::ready(Ok(compiled))
    }
}
