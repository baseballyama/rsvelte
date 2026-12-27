//! The editor's `svelte.plugin` settings, under the official Svelte extension's names: which of
//! each part's features the editor wants, with its `emmet` settings. The router reads them, and
//! every server follows them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use oxc_language_server::uri_utils::uri_to_file_path;
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::sync::watch;

use super::emmet::{self, Emmet};
use super::rpc::Message;

/// The section the router asks the editor for, beside Emmet's.
const SECTION: &str = "svelte.plugin";

/// The settings as they are now, for a server that follows them.
pub(super) type Current = watch::Receiver<Arc<Plugins>>;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(super) struct Plugins {
    pub(super) typescript: TypeScript,
    #[serde(rename = "css")]
    pub(super) stylesheet: Stylesheet,
    #[serde(rename = "html")]
    pub(super) markup: Markup,
    pub(super) svelte: Svelte,
    #[serde(skip)]
    pub(super) emmet: Emmet,
}

/// A feature's own switch, on unless the editor turns it off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct Switch {
    pub(super) enable: bool,
}

impl Default for Switch {
    fn default() -> Self {
        Self { enable: true }
    }
}

/// The switches of the completions Emmet has a part in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct Completions {
    pub(super) enable: bool,
    /// Whether abbreviations are expanded.
    pub(super) emmet: bool,
}

impl Default for Completions {
    fn default() -> Self {
        Self {
            enable: true,
            emmet: true,
        }
    }
}

/// A part's settings: its own switch, which turns off each of its features, and theirs.
macro_rules! part {
    ($name:ident { $($feature:ident: $switch:ty),* $(,)? } $($other:ident: $type:ty),*) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub(super) struct $name {
            #[serde(flatten)]
            pub(super) whole: Switch,
            $(pub(super) $feature: $switch,)*
            $(pub(super) $other: $type,)*
        }

        impl $name {
            const fn settle(&mut self) {
                if !self.whole.enable {
                    $(self.$feature.enable = false;)*
                }
            }
        }
    };
}

part!(TypeScript {
    diagnostics: Switch,
    hover: Switch,
    completions: Switch,
    code_actions: Switch,
    signature_help: Switch,
    semantic_tokens: Switch,
    document_symbols: Switch,
    workspace_symbols: Switch,
});
part!(Stylesheet {
    diagnostics: Switch,
    hover: Switch,
    completions: Completions,
    document_colors: Switch,
    color_presentations: Switch,
    document_symbols: Switch,
    selection_range: Switch,
} globals: String);
part!(Markup {
    hover: Switch,
    completions: Completions,
    tag_complete: Switch,
    document_symbols: Switch,
    linked_editing: Switch,
});
part!(Svelte {
    diagnostics: Switch,
    hover: Switch,
    completions: Switch,
    format: Switch,
    rename: Switch,
    code_actions: Switch,
    selection_range: Switch,
    document_highlight: Switch,
} compiler_warnings: HashMap<String, Level>, default_script_language: ScriptLanguage);

/// The language of a script that an edit adds to a component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub(super) enum ScriptLanguage {
    #[serde(rename = "ts")]
    TypeScript,
    #[default]
    #[serde(rename = "none", other)]
    JavaScript,
}

impl ScriptLanguage {
    pub(super) const fn start_tag(self) -> &'static str {
        match self {
            Self::TypeScript => "<script lang=\"ts\">",
            Self::JavaScript => "<script>",
        }
    }
}

/// What the editor makes of a compiler warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Level {
    Ignore,
    Error,
    #[serde(other)]
    Warning,
}

impl Plugins {
    /// Takes the settings of `section`, where it reads as them, and leaves Emmet's.
    fn set_plugin(&mut self, section: &RawValue) {
        let mut read: Self = match serde_json::from_str(section.get()) {
            Ok(read) => read,
            Err(error) => {
                eprintln!("rsvelte lsp: the `{SECTION}` settings do not read: {error}");
                return;
            }
        };
        read.typescript.settle();
        read.stylesheet.settle();
        read.markup.settle();
        read.svelte.settle();
        read.emmet = std::mem::take(&mut self.emmet);
        *self = read;
    }

    /// Takes the Emmet settings of `section`, where it reads as them.
    fn set_emmet(&mut self, section: &RawValue, folder: Option<&Path>) {
        if let Some(read) = Emmet::read(section, folder) {
            self.emmet = read;
        }
    }

    /// Whether the checker answers `method` in a component, or for the workspace.
    pub(super) fn checker_answers(&self, method: &str) -> bool {
        let typescript = &self.typescript;
        match method {
            "textDocument/hover" => typescript.hover.enable,
            "textDocument/completion" => typescript.completions.enable,
            "textDocument/signatureHelp" => typescript.signature_help.enable,
            "textDocument/codeAction" => typescript.code_actions.enable,
            "textDocument/semanticTokens/full" | "textDocument/semanticTokens/range" => {
                typescript.semantic_tokens.enable
            }
            "textDocument/documentSymbol" => typescript.document_symbols.enable,
            "workspace/symbol" => typescript.workspace_symbols.enable,
            "textDocument/documentHighlight" => {
                typescript.whole.enable && self.svelte.document_highlight.enable
            }
            _ => typescript.whole.enable,
        }
    }
}

/// Where the router gets the settings from and gives them to the servers.
pub(super) struct Feed {
    settings: watch::Sender<Arc<Plugins>>,
    /// What the editor gave as it started, which counts while it answers that it has none.
    first: Plugins,
    /// Whether the editor answers `workspace/configuration`.
    editor_answers: bool,
    /// Whether the editor tells of changed settings only a server that registers for them.
    registers: bool,
    /// The folder whose settings count, as the editor names it.
    folder: Option<String>,
}

/// The settings before the editor gives any, and where they change.
pub(super) fn feed() -> (Feed, Current) {
    let (settings, current) = watch::channel(Arc::default());
    let feed = Feed {
        settings,
        first: Plugins::default(),
        editor_answers: false,
        registers: false,
        folder: None,
    };
    (feed, current)
}

impl Feed {
    /// Reads what the editor's `initialize` says of its settings.
    pub(super) fn initialize(&mut self, request: &Message) {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Parameters {
            #[serde(default)]
            capabilities: Capabilities,
            root_uri: Option<String>,
            workspace_folders: Option<Vec<Folder>>,
            initialization_options: Option<Box<RawValue>>,
        }
        #[derive(Default, Deserialize)]
        struct Capabilities {
            workspace: Option<Workspace>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Workspace {
            configuration: Option<bool>,
            did_change_configuration: Option<Dynamic>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Dynamic {
            dynamic_registration: Option<bool>,
        }
        #[derive(Deserialize)]
        struct Folder {
            uri: String,
        }
        #[derive(Deserialize)]
        struct Options {
            configuration: Option<Sections>,
        }
        let Some(parameters) = (request.parameters.as_deref())
            .and_then(|given| serde_json::from_str::<Parameters>(given.get()).ok())
        else {
            return;
        };
        if let Some(workspace) = parameters.capabilities.workspace {
            self.editor_answers = workspace.configuration == Some(true);
            self.registers = (workspace.did_change_configuration)
                .is_some_and(|changes| changes.dynamic_registration == Some(true));
        }
        self.folder = (parameters.workspace_folders.into_iter().flatten().next())
            .map(|folder| folder.uri)
            .or(parameters.root_uri);
        let options = (parameters.initialization_options)
            .and_then(|options| serde_json::from_str::<Options>(options.get()).ok());
        if let Some(sections) = options.and_then(|options| options.configuration) {
            self.set(&sections);
            self.first = (**self.settings.borrow()).clone();
        }
    }

    /// The request that has the editor tell of each change of its settings, where it needs one.
    pub(super) fn registration(&self) -> Option<Message> {
        let registration = concat!(
            r#"{"registrations":[{"id":"rsvelte-settings","#,
            r#""method":"workspace/didChangeConfiguration"}]}"#,
        );
        self.registers.then(|| {
            Message::notification(
                "client/registerCapability",
                RawValue::from_string(registration.to_owned()).ok(),
            )
        })
    }

    /// The request for the settings, where the editor answers it.
    pub(super) fn question(&self) -> Option<Message> {
        if !self.editor_answers {
            return None;
        }
        let scope = (self.folder.as_ref())
            .and_then(|folder| serde_json::to_string(folder).ok())
            .map_or_else(String::new, |folder| format!(r#""scopeUri":{folder},"#));
        let items = [SECTION, emmet::SECTION]
            .map(|section| format!(r#"{{{scope}"section":"{section}"}}"#))
            .join(",");
        let items = format!(r#"{{"items":[{items}]}}"#);
        Some(Message::notification(
            "workspace/configuration",
            RawValue::from_string(items).ok(),
        ))
    }

    /// Reads the editor's answer to [`Self::question`]: `null` where it has none.
    pub(super) fn answered(&self, answer: &Message) {
        let sections = (answer.result.as_deref())
            .and_then(|result| serde_json::from_str::<Vec<Box<RawValue>>>(result.get()).ok());
        let Some([plugin, emmet]) = sections.as_deref() else {
            return;
        };
        let mut next = (**self.settings.borrow()).clone();
        if plugin.get() == "null" {
            let emmet = next.emmet;
            next = Plugins {
                emmet,
                ..self.first.clone()
            };
        } else {
            next.set_plugin(plugin);
        }
        if emmet.get() == "null" {
            next.emmet = self.first.emmet.clone();
        } else {
            next.set_emmet(emmet, self.directory().as_deref());
        }
        self.change(next);
    }

    /// Reads the settings a `workspace/didChangeConfiguration` holds, if it holds these.
    pub(super) fn given(&self, notification: &Message) {
        #[derive(Deserialize)]
        struct Changed {
            settings: Option<Sections>,
        }
        let sections = (notification.parameters.as_deref())
            .and_then(|given| serde_json::from_str::<Changed>(given.get()).ok())
            .and_then(|changed| changed.settings);
        if let Some(sections) = sections {
            self.set(&sections);
        }
    }

    fn set(&self, sections: &Sections) {
        let mut next = (**self.settings.borrow()).clone();
        if let Some(plugin) = (sections.svelte.as_ref()).and_then(|svelte| svelte.plugin.as_ref()) {
            next.set_plugin(plugin);
        }
        if let Some(emmet) = &sections.emmet {
            next.set_emmet(emmet, self.directory().as_deref());
        }
        self.change(next);
    }

    /// The path of the folder whose settings count.
    fn directory(&self) -> Option<PathBuf> {
        let uri = self.folder.as_ref()?.parse().ok()?;
        uri_to_file_path(&uri).map(Cow::into_owned)
    }

    fn change(&self, plugins: Plugins) {
        self.settings.send_if_modified(|current| {
            let changed = **current != plugins;
            if changed {
                *current = Arc::new(plugins);
            }
            changed
        });
    }
}

/// The editor's settings by their section, as it gives them unasked.
#[derive(Deserialize)]
struct Sections {
    svelte: Option<Extension>,
    emmet: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
struct Extension {
    plugin: Option<Box<RawValue>>,
}

#[cfg(test)]
mod tests;
