//! The editor's `svelte.plugin` settings, under the official Svelte extension's names: which of
//! each part's features the editor wants. The router reads them, and every server follows them.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::sync::watch;

use super::rpc::Message;

/// The section the router asks the editor for.
const SECTION: &str = "svelte.plugin";

/// The settings as they are now, for a server that follows them.
pub(super) type Current = watch::Receiver<Arc<Plugins>>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct Plugins {
    pub(super) typescript: TypeScript,
    #[serde(rename = "css")]
    pub(super) stylesheet: Stylesheet,
    #[serde(rename = "html")]
    pub(super) markup: Markup,
    pub(super) svelte: Svelte,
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

/// A part's settings: its own switch, which turns off each of its features, and theirs.
macro_rules! part {
    ($name:ident { $($feature:ident),* $(,)? } $($other:ident: $type:ty),*) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub(super) struct $name {
            #[serde(flatten)]
            pub(super) whole: Switch,
            $(pub(super) $feature: Switch,)*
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
    diagnostics,
    hover,
    completions,
    code_actions,
    signature_help,
    semantic_tokens,
});
part!(Stylesheet {
    diagnostics,
    hover,
    completions,
    document_colors,
    color_presentations,
    document_symbols,
    selection_range,
});
part!(Markup {
    hover,
    completions,
    tag_complete,
    document_symbols,
    linked_editing,
});
part!(Svelte {
    diagnostics,
    format,
    rename,
    code_actions,
    selection_range,
    document_highlight,
} compiler_warnings: HashMap<String, Level>);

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
    /// The settings of `section`, where it reads as them.
    fn read(section: &RawValue) -> Option<Self> {
        let mut read: Self = match serde_json::from_str(section.get()) {
            Ok(read) => read,
            Err(error) => {
                eprintln!("rsvelte lsp: the `{SECTION}` settings do not read: {error}");
                return None;
            }
        };
        read.typescript.settle();
        read.stylesheet.settle();
        read.markup.settle();
        read.svelte.settle();
        Some(read)
    }

    /// Whether the checker answers `method` in a component.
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
        if let Some(plugin) = options
            .and_then(|o| o.configuration)
            .and_then(Sections::plugin)
        {
            self.set(&plugin);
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
        let items = format!(r#"{{"items":[{{{scope}"section":"{SECTION}"}}]}}"#);
        Some(Message::notification(
            "workspace/configuration",
            RawValue::from_string(items).ok(),
        ))
    }

    /// Reads the editor's answer to [`Self::question`]: `null` where it has none.
    pub(super) fn answered(&self, answer: &Message) {
        let sections = (answer.result.as_deref())
            .and_then(|result| serde_json::from_str::<Vec<Box<RawValue>>>(result.get()).ok());
        match sections.as_deref() {
            Some([section]) if section.get() == "null" => self.change(self.first.clone()),
            Some([section]) => self.set(section),
            _ => {}
        }
    }

    /// Reads the settings a `workspace/didChangeConfiguration` holds, if it holds these.
    pub(super) fn given(&self, notification: &Message) {
        #[derive(Deserialize)]
        struct Changed {
            settings: Option<Sections>,
        }
        let plugin = (notification.parameters.as_deref())
            .and_then(|given| serde_json::from_str::<Changed>(given.get()).ok())
            .and_then(|changed| changed.settings)
            .and_then(Sections::plugin);
        if let Some(plugin) = plugin {
            self.set(&plugin);
        }
    }

    fn set(&self, section: &RawValue) {
        if let Some(read) = Plugins::read(section) {
            self.change(read);
        }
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
}

#[derive(Deserialize)]
struct Extension {
    plugin: Option<Box<RawValue>>,
}

impl Sections {
    fn plugin(self) -> Option<Box<RawValue>> {
        self.svelte?.plugin
    }
}

#[cfg(test)]
mod tests;
