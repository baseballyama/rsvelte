//! TypeScript's features in Svelte components, and in scripts where the editor wants them, such as
//! hover and completion, from the language server of the type checker that `rsvelte typecheck`
//! runs. The checker reads each component through the content mapper the check reads it through,
//! from a tsconfig that extends the folder's and exists only in the checker's memory.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use oxc_language_server::uri_utils::file_path_to_uri;
use rsvelte_kernel::source::paths;
use rsvelte_typescript_check::{MappedLanguages, TypeChecker, TypeCheckers, TypeScriptEnv};
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::io::{AsyncRead, AsyncWrite, BufReader};
use tokio::sync::mpsc;
use tower_lsp_server::gen_lsp_types::InitializeParams;

use self::added_lines::AddedLines;
use self::asks::Asks;
use self::component_references::References;
use self::documents::Documents;
use self::projected::Projected;
pub(super) use self::scripts::scripts;
use self::scripts::{Scripts, Wanted};
use self::settings::{Route, Settings};
use self::sveltekit::SvelteKit;
use super::folders::{Folder, folders};
use super::plugins::Current;
use super::rpc::{self, Message};
use crate::configuration;

mod added_lines;
mod asks;
mod component_references;
mod documents;
mod projected;
mod scripts;
mod settings;
mod sveltekit;

/// The requests the checker answers for the editor.
pub(super) const METHODS: &[&str] = &[
    "textDocument/hover",
    "textDocument/completion",
    "completionItem/resolve",
    "textDocument/signatureHelp",
    "textDocument/definition",
    "textDocument/typeDefinition",
    "textDocument/implementation",
    "textDocument/references",
    "textDocument/documentHighlight",
    "textDocument/prepareRename",
    "textDocument/rename",
    "textDocument/codeAction",
    "textDocument/inlayHint",
    "textDocument/semanticTokens/full",
    "textDocument/semanticTokens/range",
    "textDocument/prepareCallHierarchy",
    "callHierarchy/incomingCalls",
    "callHierarchy/outgoingCalls",
    "textDocument/documentSymbol",
    "workspace/symbol",
    "textDocument/codeLens",
    "codeLens/resolve",
    component_references::METHOD,
];

/// The capabilities that tell the editor the checker answers [`METHODS`].
pub(super) const CAPABILITIES: &[&str] = &[
    "hoverProvider",
    "completionProvider",
    "signatureHelpProvider",
    "definitionProvider",
    "typeDefinitionProvider",
    "implementationProvider",
    "referencesProvider",
    "documentHighlightProvider",
    "renameProvider",
    "codeActionProvider",
    "inlayHintProvider",
    "semanticTokensProvider",
    "callHierarchyProvider",
    "codeLensProvider",
    "workspaceSymbolProvider",
];

/// The requests of the checker that the editor answers, beside those for its settings.
const TO_EDITOR: &[&str] = &["workspace/inlayHint/refresh", "workspace/codeLens/refresh"];

/// Whether the document at `uri` is a component.
pub(super) fn components(uri: &str) -> bool {
    uri.ends_with(".svelte")
}

/// The name of the tsconfig the checker opens in each folder. The editor opens none of this name,
/// so the checker reads only the text given here.
const CONFIG: &str = ".rsvelte.tsconfig.json";
/// Where in a folder the content mapper's package is written: the checker starts a mapper only
/// from a package in the workspace.
const PACKAGE: &[&str] = &["node_modules", ".cache", "rsvelte", "content-mapper"];

/// Serves the router on `input` and `output` with the checker of the first workspace folder that
/// type checks, until the router or the checker stops. `in_scripts`: it answers in scripts as in
/// components, else only as the editor's initialization options say.
pub(super) async fn serve(
    in_scripts: bool,
    plugins: Current,
    input: impl AsyncRead + Send + Unpin + 'static,
    output: impl AsyncWrite + Send + Unpin + 'static,
) {
    let mut input = BufReader::new(input);
    let (router, written) = rpc::writer(output);
    let Some(initialize) = next(&mut input).await else {
        return;
    };
    let parameters = (initialize.parameters.as_deref())
        .and_then(|parameters| serde_json::from_str::<InitializeParams>(parameters.get()).ok());
    #[expect(
        deprecated,
        reason = "a client without workspace folders sends only its root"
    )]
    let folders = (parameters.as_ref()).map_or_else(Vec::new, |parameters| {
        folders(
            parameters.root_uri.as_ref(),
            parameters
                .workspace_folders_initialize_params
                .workspace_folders
                .as_ref(),
        )
    });
    let given: Vec<PathBuf> = folders.iter().map(|folder| folder.given.clone()).collect();
    let prepared = tokio::task::spawn_blocking(move || prepare(&folders)).await;
    let Ok(prepared) = prepared else {
        return;
    };
    let editor_answers = parameters.as_ref().is_some_and(|parameters| {
        (parameters.capabilities.workspace.as_ref())
            .and_then(|workspace| workspace.configuration)
            .unwrap_or(false)
    });
    for problem in &prepared.problems {
        drop(router.send(log(problem)));
    }
    let started = prepared.checker.as_ref().map(|(checker, directory)| {
        tokio::process::Command::new(&checker.program)
            .args(&checker.arguments)
            .args(["--lsp", "--stdio"])
            .current_dir(directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
    });
    match started {
        Some(Ok(mut child)) => {
            let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                return;
            };
            let (written, writing) = rpc::writer(stdin);
            let sveltekit = Arc::new(SvelteKit::default());
            let (checker, mut messages) = mpsc::unbounded_channel();
            let typed = Arc::clone(&sveltekit);
            tokio::spawn(async move {
                while let Some(message) = messages.recv().await {
                    if written.send(typed.to_checker(message)).is_err() {
                        return;
                    }
                }
            });
            let documents = Arc::new(Documents::default());
            let asks = Arc::new(Asks::default());
            let wanted = Wanted::read(in_scripts, initialize.parameters.as_deref());
            let proxy = Arc::new(Proxy {
                settings: Settings::new(editor_answers),
                references: Arc::new(References::new(
                    given,
                    Arc::clone(&documents),
                    Arc::clone(&asks),
                )),
                scripts: Scripts::new(wanted, Arc::clone(&asks)),
                asks,
                added_lines: AddedLines::new(Arc::clone(&documents), plugins),
                projected: Projected::new(Arc::clone(&documents)),
                sveltekit,
                documents,
            });
            let answering =
                from_checker(stdout, checker.clone(), router.clone(), Arc::clone(&proxy));
            let ends = (&checker, &router);
            // Either side's end is this server's: the editor's `exit`, or the checker's.
            tokio::select! {
                () = to_checker(&mut input, initialize, ends, &prepared.configs, &proxy) => {}
                () = answering => {}
            }
            // The checker has nothing to save, and one that hangs would keep the editor waiting.
            drop(child.kill().await);
            drop(checker);
            drop(writing.await);
        }
        Some(Err(error)) => {
            drop(router.send(log(&format!("the type checker does not start: {error}"))));
            idle(&mut input, initialize, &router).await;
        }
        None => idle(&mut input, initialize, &router).await,
    }
    drop(router);
    drop(written.await);
}

/// The router's next message, until its input ends.
async fn next(input: &mut BufReader<impl AsyncRead + Unpin>) -> Option<Message> {
    loop {
        let body = rpc::read(input).await.ok()??;
        if let Ok(message) = serde_json::from_slice(&body) {
            return Some(message);
        }
    }
}

/// Answers each request with no result, for a workspace without a checker.
async fn idle(
    input: &mut BufReader<impl AsyncRead + Unpin>,
    initialize: Message,
    router: &mpsc::UnboundedSender<Message>,
) {
    let mut request = Some(initialize);
    while let Some(message) = request.take() {
        match (message.id, message.method.as_deref()) {
            (Some(id), Some(_)) => drop(router.send(Message::empty(id))),
            (None, Some("exit")) => return,
            _ => {}
        }
        request = next(input).await;
    }
}

/// What the server keeps between the editor's messages and the checker's.
struct Proxy {
    settings: Settings,
    documents: Arc<Documents>,
    asks: Arc<Asks>,
    references: Arc<References>,
    scripts: Scripts,
    added_lines: AddedLines,
    projected: Projected,
    sveltekit: Arc<SvelteKit>,
}

/// Hands the router's messages to the checker: `initialize` as the checker needs it, after
/// `initialized` the tsconfig of each folder, and the editor's settings as [`Settings`] reads them.
/// The server answers the official server's component references itself, with the checker's help.
async fn to_checker(
    input: &mut BufReader<impl AsyncRead + Unpin>,
    mut initialize: Message,
    (checker, router): (
        &mpsc::UnboundedSender<Message>,
        &mpsc::UnboundedSender<Message>,
    ),
    configs: &[Opened],
    proxy: &Arc<Proxy>,
) {
    let settings = &proxy.settings;
    initialize.parameters = (initialize.parameters.as_deref())
        .and_then(for_checker)
        .or(initialize.parameters);
    drop(checker.send(initialize));
    while let Some(mut message) = next(input).await {
        // The checker may hang as it shuts down, so it is stopped at `exit` instead.
        match (message.method.as_deref(), &message.id) {
            (Some("shutdown"), Some(id)) => {
                drop(router.send(Message::empty(id.clone())));
                continue;
            }
            (Some("exit"), None) => return,
            _ => {}
        }
        // The checker reads `null` parameters, which some clients send, as wrong ones.
        if message
            .parameters
            .as_deref()
            .is_some_and(|parameters| parameters.get() == "null")
        {
            message.parameters = None;
        }
        if message.is_response() {
            message = settings.answered(message);
        } else if message.method.as_deref() == Some(component_references::METHOD) {
            if let Some(id) = message.id.take() {
                let parameters = message.parameters.as_deref();
                proxy.references.find(id, parameters, checker, router);
            }
            continue;
        } else if message.method.as_deref() == Some("workspace/didChangeConfiguration") {
            match settings.changed(&message) {
                Route::Editor(request) => drop(router.send(request)),
                Route::Checker(change) => drop(checker.send(change)),
            }
            continue;
        }
        if is_foreign_trigger(&message) {
            drop(message.id.map(|id| router.send(Message::empty(id))));
            continue;
        }
        let Some(mut message) = proxy.scripts.ask(message, checker, router) else {
            continue;
        };
        if message.method.as_deref() == Some("textDocument/references")
            && let Some(id) = message.id.take()
        {
            let asking =
                Arc::clone(&proxy.references).at(message.parameters.as_deref(), checker.clone());
            let (proxy, router) = (Arc::clone(proxy), router.clone());
            tokio::spawn(async move {
                // The checker stopped where it has no answer, and so does this server.
                if let Some(mut answer) = asking.await {
                    answer.id = Some(id);
                    drop(router.send(proxy.scripts.answered(answer)));
                }
            });
            continue;
        }
        proxy.documents.read(&message);
        proxy.added_lines.ask(&message);
        proxy.projected.ask(&message);
        let initialized = message.method.as_deref() == Some("initialized");
        drop(checker.send(message));
        if initialized {
            for config in configs {
                drop(checker.send(config.message()));
            }
        }
    }
}

/// The characters the checker completes after.
const TRIGGER_CHARACTERS: &[&str] = &[".", "\"", "'", "`", "/", "@", "<", "#", " ", "*"];

/// Whether a completion is asked for after a character that only another server completes after.
fn is_foreign_trigger(message: &Message) -> bool {
    #[derive(Deserialize)]
    struct Parameters {
        context: Option<Context>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Context {
        trigger_character: Option<String>,
    }
    if message.method.as_deref() != Some("textDocument/completion") {
        return false;
    }
    (message.parameters.as_deref())
        .and_then(|given| serde_json::from_str::<Parameters>(given.get()).ok())
        .and_then(|given| given.context?.trigger_character)
        .is_some_and(|trigger| !TRIGGER_CHARACTERS.contains(&trigger.as_str()))
}

/// Hands the checker's answers to the router, and answers the checker's own requests: the editor
/// shows only what [`METHODS`] answer, and [`Settings`] routes its configuration requests.
async fn from_checker(
    output: impl AsyncRead + Unpin,
    checker: mpsc::UnboundedSender<Message>,
    router: mpsc::UnboundedSender<Message>,
    proxy: Arc<Proxy>,
) {
    let settings = &proxy.settings;
    let mut output = BufReader::new(output);
    while let Some(message) = next(&mut output).await {
        let message = proxy.sveltekit.to_editor(message);
        match (&message.id, message.method.as_deref()) {
            (Some(_), None) => {
                if let Some(answer) = proxy.asks.answered(message) {
                    let answer = proxy.scripts.answered(answer);
                    let answer = proxy.added_lines.answered(answer);
                    drop(router.send(proxy.projected.answered(answer)));
                }
            }
            (Some(id), Some("workspace/configuration")) => {
                match settings.requested(id.clone(), message) {
                    Route::Editor(request) => drop(router.send(request)),
                    Route::Checker(answer) => drop(checker.send(answer)),
                }
            }
            (Some(_), Some(method)) if TO_EDITOR.contains(&method) => drop(router.send(message)),
            (Some(id), Some(_)) => drop(checker.send(Message::empty(id.clone()))),
            // Its diagnostics are the type check's, which the editor already gets.
            (None, _) => {}
        }
    }
}

/// The initialize parameters of the editor, as the checker needs them: with the option that lets
/// it run a content mapper, and the editor's command that shows the places a code lens counts;
/// asking for its configuration, which this server answers; and without
/// the position encodings the editor offers, since the router answers that positions count UTF-16
/// code units, as the protocol does by default.
fn for_checker(parameters: &RawValue) -> Option<Box<RawValue>> {
    let mut parameters: Object = serde_json::from_str(parameters.get()).ok()?;
    let given = object(parameters.get("initializationOptions").map(AsRef::as_ref));
    let mut options = Object::new();
    if let Some(command) = given.and_then(|mut given| given.remove(SHOW_LOCATIONS)) {
        options.insert(SHOW_LOCATIONS.to_owned(), command);
    }
    options.insert(
        "runExternalCode".to_owned(),
        RawValue::from_string("true".to_owned()).ok()?,
    );
    parameters.insert("initializationOptions".to_owned(), raw(&options)?);
    let mut capabilities = object(parameters.get("capabilities").map(AsRef::as_ref))?;
    let mut general = object(capabilities.get("general").map(AsRef::as_ref))?;
    general.remove("positionEncodings");
    let mut workspace = object(capabilities.get("workspace").map(AsRef::as_ref))?;
    let asks = RawValue::from_string("true".to_owned()).ok()?;
    workspace.insert("configuration".to_owned(), asks);
    capabilities.insert("general".to_owned(), raw(&general)?);
    capabilities.insert("workspace".to_owned(), raw(&workspace)?);
    parameters.insert("capabilities".to_owned(), raw(&capabilities)?);
    raw(&parameters)
}

/// The initialization option that names the editor's command for the places a code lens counts.
const SHOW_LOCATIONS: &str = "codeLensShowLocationsCommandName";

type Object = BTreeMap<String, Box<RawValue>>;

/// The members of `value`, none where it is absent.
fn object(value: Option<&RawValue>) -> Option<Object> {
    value.map_or_else(
        || Some(Object::new()),
        |value| serde_json::from_str(value.get()).ok(),
    )
}

fn raw(object: &Object) -> Option<Box<RawValue>> {
    serde_json::value::to_raw_value(object).ok()
}

fn log(message: &str) -> Message {
    let message = serde_json::to_string(&format!("rsvelte: {message}")).unwrap_or_default();
    let parameters = RawValue::from_string(format!(r#"{{"type":3,"message":{message}}}"#)).ok();
    Message::notification("window/logMessage", parameters)
}

/// What the checker needs before it starts.
struct Prepared {
    /// The checker of the first folder that type checks, and that folder.
    checker: Option<(TypeChecker, PathBuf)>,
    /// The tsconfig the checker opens in each folder that type checks and has a tsconfig.
    configs: Vec<Opened>,
    /// Why a folder gets no TypeScript features, for the editor's log.
    problems: Vec<String>,
}

/// A document the checker gets as open, which the editor does not have.
struct Opened {
    uri: String,
    text: String,
}

impl Opened {
    fn message(&self) -> Message {
        let uri = serde_json::to_string(&self.uri).unwrap_or_default();
        let text = serde_json::to_string(&self.text).unwrap_or_default();
        let parameters = RawValue::from_string(format!(
            r#"{{"textDocument":{{"uri":{uri},"languageId":"jsonc","version":1,"text":{text}}}}}"#
        ))
        .ok();
        Message::notification("textDocument/didOpen", parameters)
    }
}

/// The checker and the tsconfigs of `folders`, as `rsvelte typecheck` run in each would check.
fn prepare(folders: &[Folder]) -> Prepared {
    let mut prepared = Prepared {
        checker: None,
        configs: Vec::new(),
        problems: Vec::new(),
    };
    for folder in folders {
        match folder_config(&folder.given) {
            Ok(Some((checker, config))) => {
                prepared.configs.extend(config);
                if prepared.checker.is_none() {
                    prepared.checker = Some((checker, folder.given.clone()));
                }
            }
            Ok(None) => {}
            Err(error) => prepared.problems.push(format!(
                "no TypeScript features in {}: {error}",
                folder.given.display()
            )),
        }
    }
    prepared
}

/// The checker `rsvelte typecheck` runs in `folder`, with the tsconfig the checker opens there,
/// after the content mapper's package is written; `None` where the folder checks no component.
fn folder_config(folder: &Path) -> Result<Option<(TypeChecker, Option<Opened>)>, String> {
    let installation = super::super::installation(super::super::TYPECHECK);
    let (reg, _) = crate::configured_registry(
        &configuration::Options::default(),
        &[],
        installation,
        folder,
    )?;
    let checker = reg.contributions::<TypeCheckers>().first();
    let mapper = (reg.contributions::<MappedLanguages>().iter())
        .find(|language| language.extension == ".svelte");
    let (Some(checker), Some(mapper)) = (checker, mapper) else {
        return Ok(None);
    };
    let tsconfig = folder.join("tsconfig.json");
    if !tsconfig.is_file() {
        return Ok(Some((checker.clone(), None)));
    }
    let modules = folder.join(PACKAGE[0]);
    if !modules.is_dir() {
        return Err(format!("{} does not exist", modules.display()));
    }
    let package = PACKAGE
        .iter()
        .fold(folder.to_owned(), |path, part| path.join(part));
    let failed = |e: std::io::Error| format!("{}: {e}", package.display());
    write_package(&package, &mapper.content_mapper).map_err(failed)?;
    let environment = package.join("environment.d.ts");
    write_environment(&environment, mapper.env.as_deref()).map_err(failed)?;
    let quoted =
        |path: &Path| serde_json::to_string(&paths::typescript(path)).map_err(|e| e.to_string());
    let text = format!(
        concat!(
            r#"{{"extends":"./tsconfig.json","#,
            r#""contentMappers":[{{"package":{},"extensions":[".svelte"],"#,
            r#""options":{{"references":[{}]}}}}]}}"#,
        ),
        quoted(&package)?,
        quoted(&environment)?
    );
    let uri = file_path_to_uri(folder.join(CONFIG))
        .ok_or_else(|| format!("{} is no file URI", folder.display()))?;
    let config = Opened {
        uri: uri.as_str().to_owned(),
        text,
    };
    Ok(Some((checker.clone(), Some(config))))
}

/// Writes the package that tells the checker to start `mapper`.
fn write_package(package: &Path, mapper: &Path) -> std::io::Result<()> {
    let mapper = serde_json::to_string(&mapper.to_string_lossy())?;
    let text = format!(
        concat!(
            r#"{{"name":"rsvelte-content-mapper","version":"{}","#,
            r#""typescript":{{"contentMapper":{{"exec":[{}]}}}}}}"#,
        ),
        env!("CARGO_PKG_VERSION"),
        mapper
    );
    std::fs::create_dir_all(package)?;
    write_changed(&package.join("package.json"), &text)
}

/// Writes at `path` what `environment` adds to a project: the declarations each component's
/// projection reads. The projection names this file, since a `files` in the tsconfig the checker
/// opens would replace the project's own.
fn write_environment(path: &Path, environment: Option<&TypeScriptEnv>) -> std::io::Result<()> {
    let mut text = String::new();
    if let Some(environment) = environment {
        for file in &environment.include {
            let file = paths::typescript(file);
            writeln!(text, "/// <reference path=\"{file}\" />").map_err(std::io::Error::other)?;
        }
        for (_, declarations) in &environment.declarations {
            text.push_str(declarations);
            text.push('\n');
        }
    }
    write_changed(path, &text)
}

/// Writes `text` at `path` unless the file holds it already.
fn write_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|written| written == text) {
        return Ok(());
    }
    std::fs::write(path, text)
}
