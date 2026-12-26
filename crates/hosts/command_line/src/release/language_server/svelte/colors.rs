//! The colors of a component's style sheet. The protocol's types hold a color's parts as `f32`, so
//! the server answers these requests under its own names, with the parts as the editor's numbers.

use rsvelte_svelte_editor::stylesheet::{self, colors};
use serde::{Deserialize, Serialize};
use tower::ServiceExt as _;
use tower::util::MapRequest;
use tower_lsp_server::gen_lsp_types::{Range, TextDocumentIdentifier, TextEdit};
use tower_lsp_server::jsonrpc::{Request, Result};
use tower_lsp_server::{ClientSocket, LspService};

use super::Svelte;
use crate::release::language_server::convert;
use crate::release::language_server::plugins::Current;

/// Each method of the protocol and the name the server answers it under.
const RENAMED: [(&str, &str); 2] = [
    ("textDocument/documentColor", "rsvelte/documentColor"),
    (
        "textDocument/colorPresentation",
        "rsvelte/colorPresentation",
    ),
];

/// The server, with the color requests renamed on their way in.
pub(in crate::release) type Renaming = MapRequest<LspService<Svelte>, fn(Request) -> Request>;

pub(in crate::release::language_server) fn service(plugins: Current) -> (Renaming, ClientSocket) {
    let (service, socket) = LspService::build(|_| Svelte::new(plugins))
        .custom_method(RENAMED[0].1, Svelte::exact_colors)
        .custom_method(RENAMED[1].1, Svelte::exact_presentations)
        .custom_method(super::tag_close::METHOD, Svelte::tag_close)
        .custom_method(super::compiled::METHOD, Svelte::compiled)
        .custom_method(super::file_references::METHOD, Svelte::file_references)
        .custom_method(super::sveltekit_files::METHOD, Svelte::sveltekit_files)
        .custom_method(super::extract::METHOD, Svelte::extract_component)
        .finish();
    let rename: fn(Request) -> Request = renamed;
    (service.map_request(rename), socket)
}

fn renamed(request: Request) -> Request {
    let Some(&(_, own)) = RENAMED.iter().find(|(name, _)| *name == request.method()) else {
        return request;
    };
    let (_, id, parameters) = request.into_parts();
    let mut renamed = Request::build(own);
    if let Some(id) = id {
        renamed = renamed.id(id);
    }
    if let Some(parameters) = parameters {
        renamed = renamed.params(parameters);
    }
    renamed.finish()
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Color {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocumentColorParameters {
    text_document: TextDocumentIdentifier,
}

#[derive(Serialize)]
struct ColorInformation {
    range: Range,
    color: Color,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ColorPresentationParameters {
    text_document: TextDocumentIdentifier,
    color: Color,
    range: Range,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ColorPresentation {
    label: String,
    text_edit: TextEdit,
}

impl Svelte {
    fn exact_colors(
        &self,
        DocumentColorParameters { text_document }: DocumentColorParameters,
    ) -> impl Future<Output = Result<Vec<ColorInformation>>> + Send {
        if !self.plugins.borrow().stylesheet.document_colors.enable {
            return std::future::ready(Ok(Vec::new()));
        }
        let found = self.answer(&text_document.uri, |component, text| {
            let Some(sheet) = stylesheet::of(component, text).ok().flatten() else {
                return Vec::new();
            };
            let lines = convert::lines(text);
            (colors::colors(sheet, text).into_iter())
                .map(|(span, color)| ColorInformation {
                    range: convert::range(&lines, span),
                    color: Color {
                        red: color.red,
                        green: color.green,
                        blue: color.blue,
                        alpha: color.alpha,
                    },
                })
                .collect()
        });
        std::future::ready(Ok(found.unwrap_or_default()))
    }

    fn exact_presentations(
        &self,
        ColorPresentationParameters {
            text_document,
            color,
            range,
        }: ColorPresentationParameters,
    ) -> impl Future<Output = Result<Vec<ColorPresentation>>> + Send {
        if !self.plugins.borrow().stylesheet.color_presentations.enable {
            return std::future::ready(Ok(Vec::new()));
        }
        let in_sheet = self.answer(&text_document.uri, |component, text| {
            let Some(sheet) = stylesheet::of(component, text).ok().flatten() else {
                return false;
            };
            let lines = convert::lines(text);
            let inside = |at: tower_lsp_server::gen_lsp_types::Position| {
                lines
                    .offset(at.line + 1, at.character)
                    .is_some_and(|offset| {
                        (sheet.content.start_offset..=sheet.content.end_offset).contains(&offset)
                    })
            };
            // The official server writes a color whose range starts or ends in the style sheet.
            inside(range.start) || inside(range.end)
        });
        if in_sheet != Some(true) {
            return std::future::ready(Ok(Vec::new()));
        }
        let color = colors::Color {
            red: color.red,
            green: color.green,
            blue: color.blue,
            alpha: color.alpha,
        };
        let ways = (colors::presentations(color).into_iter())
            .map(|label| ColorPresentation {
                text_edit: TextEdit::new(range, label.clone()),
                label,
            })
            .collect();
        std::future::ready(Ok(ways))
    }
}
