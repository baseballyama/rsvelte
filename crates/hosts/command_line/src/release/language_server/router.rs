//! The server the editor talks to. It hands the editor's messages to the servers behind it and
//! theirs to the editor, with each request under an id of the side it reaches, so the editor
//! sees one server.

use std::collections::HashMap;
use std::fmt::Write as _;

pub(super) use messages::document_of;
use messages::{cancellation, cancelled, distinct, is_complete, joined, lend};
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::io::{AsyncRead, AsyncWrite, BufReader};
use tokio::sync::mpsc;

use super::plugins::Feed;
use super::rpc::{self, Id, Message};

/// A server behind the router: the end the router writes the server's input to, and the end it
/// reads the server's output from.
pub(super) struct Server {
    pub(super) name: &'static str,
    pub(super) answers: Answers,
    pub(super) input: Box<dyn AsyncWrite + Send + Unpin>,
    pub(super) output: Box<dyn AsyncRead + Send + Unpin>,
}

/// Whether a server answers a method on the document of a URI, or on none, asked at each request.
type Accepts = dyn Fn(&str, Option<&str>) -> bool + Send;

/// Which of the editor's requests a server answers.
pub(super) enum Answers {
    /// Each request that no other server answers. The first server answers these.
    Rest,
    /// Only the requests that every server answers.
    Nothing,
    /// The requests of `methods` that `documents` accepts by the method and the URI of the
    /// document, or without one. The router answers one on a document that no server accepts with
    /// no result, and lends the editor the `capabilities` of the server's answer to `initialize`.
    /// Where the server has no answer, a later server that answers the method does.
    Features {
        methods: &'static [&'static str],
        capabilities: &'static [&'static str],
        documents: Box<Accepts>,
    },
}

enum Event {
    Editor(Message),
    EditorClosed,
    Server(usize, Message),
    ServerClosed(usize),
}

/// Routes between the editor, on `input` and `output`, and `servers` until the editor or every
/// server stops, and gives the editor's settings to `settings`.
pub(super) async fn serve(
    input: impl AsyncRead + Send + Unpin + 'static,
    output: impl AsyncWrite + Send + Unpin + 'static,
    servers: Vec<Server>,
    settings: Feed,
) {
    let (events, mut received) = mpsc::unbounded_channel();
    tokio::spawn(read_all(
        input,
        events.clone(),
        Event::Editor,
        Event::EditorClosed,
    ));
    let (editor, editor_writer) = rpc::writer(output);
    let mut router = Router {
        editor,
        servers: Vec::new(),
        names: Vec::new(),
        answers: Vec::new(),
        open: servers.len(),
        next_id: 0,
        requests: HashMap::new(),
        shared: HashMap::new(),
        by_editor: HashMap::new(),
        server_requests: HashMap::new(),
        published: HashMap::new(),
        settings,
        asked_settings: None,
    };
    for (index, server) in servers.into_iter().enumerate() {
        tokio::spawn(read_all(
            server.output,
            events.clone(),
            move |message| Event::Server(index, message),
            Event::ServerClosed(index),
        ));
        router.servers.push(Some(rpc::writer(server.input).0));
        router.names.push(server.name);
        router.answers.push(server.answers);
    }
    drop(events);
    while let Some(event) = received.recv().await {
        let go_on = match event {
            Event::Editor(message) => {
                router.on_editor(message);
                true
            }
            Event::EditorClosed => false,
            Event::Server(index, message) => {
                router.on_server(index, message);
                true
            }
            Event::ServerClosed(index) => router.closed(index),
        };
        if !go_on {
            break;
        }
    }
    // The editor's writer ends once it has written what the router queued.
    drop(router);
    drop(editor_writer.await);
}

/// The requests every server answers, so that each starts and stops with the editor. The first
/// server's answer is the editor's.
const EVERY_SERVER: &[&str] = &["initialize", "shutdown"];

/// The requests every feature server that answers them on the document answers, the editor
/// getting all their items in one list, as the official Svelte server lists each plugin's.
const JOINED: &[Joined] = &[
    Joined {
        method: "textDocument/completion",
        with_first: false,
        shape: Shape::CompletionList,
    },
    // The fixes of lint problems beside TypeScript's, as the editor shows them together.
    Joined {
        method: "textDocument/codeAction",
        with_first: true,
        shape: Shape::Array,
    },
    Joined {
        method: "textDocument/documentSymbol",
        with_first: false,
        shape: Shape::Outline,
    },
];

/// A request whose answers the router joins.
struct Joined {
    method: &'static str,
    /// The first server, which answers every request no feature server does, answers it too.
    with_first: bool,
    shape: Shape,
}

/// How a joined answer lists its items.
#[derive(Clone, Copy)]
pub(super) enum Shape {
    /// A completion list, incomplete where one of the answers is.
    CompletionList,
    Array,
    /// Symbols, each in the one whose range holds it, where they nest.
    Outline,
}

/// The `data` of a completion item that needs no resolve, which the router answers itself.
pub(super) const COMPLETE: &str = "rsvelte:complete";

struct Router {
    editor: mpsc::UnboundedSender<Message>,
    /// `None` for a server that stopped.
    servers: Vec<Option<mpsc::UnboundedSender<Message>>>,
    names: Vec<&'static str>,
    answers: Vec<Answers>,
    /// How many servers still run.
    open: usize,
    next_id: i64,
    /// What each request a server answers is for, by the server and the id it got.
    requests: HashMap<(usize, Id), Asked>,
    /// Each request of the editor that every server answers, until the last one does.
    shared: HashMap<i64, Shared>,
    /// The server and its id of each request of the editor, for the editor's cancellation.
    by_editor: HashMap<Id, (usize, Id)>,
    /// The server and its id of each request it sent the editor, by the id the editor got.
    server_requests: HashMap<Id, (usize, Id)>,
    /// The diagnostics each server published last for a document, by the server and the URI.
    published: HashMap<(usize, String), Vec<Box<RawValue>>>,
    settings: Feed,
    /// The id of the router's last request for the settings; an answer to an earlier one is old.
    asked_settings: Option<Id>,
}

/// What a server's answer is for.
enum Asked {
    /// The editor's request of this id, which this server alone answers; with the request where a
    /// later server answers it too.
    Alone(Id, Option<Message>),
    /// The editor's request that several servers answer, by its key in `shared`.
    Shared(i64),
}

/// How the answers of several servers make the editor's.
enum Combined {
    /// The first server's, with the capabilities the feature servers lend.
    Lent,
    /// Every answer's items in one list.
    Joined(Shape),
}

struct Shared {
    editor_id: Id,
    combined: Combined,
    /// How many servers have yet to answer.
    waiting: usize,
    /// Each server's answer, by the server.
    answers: Vec<Option<Message>>,
}

impl Router {
    const fn fresh(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn on_editor(&mut self, mut message: Message) {
        if message.is_response() {
            if message.id.is_some() && message.id == self.asked_settings {
                self.asked_settings = None;
                self.settings.answered(&message);
                return;
            }
            let Some((server, id)) =
                (message.id.take()).and_then(|id| self.server_requests.remove(&id))
            else {
                return;
            };
            message.id = Some(id);
            self.send(server, message);
            return;
        }
        if let Some(editor_id) = message.id.take() {
            let method = message.method.as_deref().unwrap_or_default();
            if EVERY_SERVER.contains(&method) {
                if method == "initialize" {
                    self.settings.initialize(&message);
                }
                self.ask_every_server(&editor_id, &message);
                return;
            }
            if method == "completionItem/resolve" && is_complete(&message) {
                let mut answer = Message::empty(editor_id);
                answer.result = message.parameters;
                self.to_editor(answer);
                return;
            }
            if let Some(joined) = JOINED.iter().find(|joined| joined.method == method) {
                let mut servers = self.servers_of(&message);
                if joined.with_first && self.servers[0].is_some() {
                    servers.insert(0, 0);
                }
                if servers.len() > 1 {
                    let combined = Combined::Joined(joined.shape);
                    self.ask_servers(&editor_id, &message, &servers, combined);
                    return;
                }
            }
            let Some(server) = self.server_of(&message, 0) else {
                self.to_editor(Message::empty(editor_id));
                return;
            };
            self.ask(server, editor_id, message);
            return;
        }
        if message.method.as_deref() == Some("$/cancelRequest") {
            let Some((server, id)) =
                cancelled(&message).and_then(|id| self.by_editor.get(&id).cloned())
            else {
                return;
            };
            message.parameters = cancellation(&id);
            self.send(server, message);
            return;
        }
        for server in 0..self.servers.len() {
            self.send(server, message.clone());
        }
        match message.method.as_deref() {
            Some("initialized") => {
                if let Some(mut registration) = self.settings.registration() {
                    // Its answer says nothing, so no one waits for it.
                    registration.id = Some(Id::Number(self.fresh()));
                    self.to_editor(registration);
                }
                self.ask_settings();
            }
            Some("workspace/didChangeConfiguration") => {
                self.settings.given(&message);
                self.ask_settings();
            }
            _ => {}
        }
    }

    /// Asks the editor for the settings, where it answers.
    fn ask_settings(&mut self) {
        if let Some(mut question) = self.settings.question() {
            question.id = Some(Id::Number(self.fresh()));
            self.asked_settings.clone_from(&question.id);
            self.to_editor(question);
        }
    }

    /// Sends the editor's request `editor_id` to `server`.
    fn ask(&mut self, server: usize, editor_id: Id, mut message: Message) {
        let id = Id::Number(self.fresh());
        let then = self
            .server_of(&message, server + 1)
            .is_some()
            .then(|| message.clone());
        (self.requests).insert((server, id.clone()), Asked::Alone(editor_id.clone(), then));
        self.by_editor.insert(editor_id, (server, id.clone()));
        message.id = Some(id);
        self.send(server, message);
    }

    /// The server from `first` on that answers `request`; `None` where none answers it on its
    /// document.
    fn server_of(&self, request: &Message, first: usize) -> Option<usize> {
        let method = request.method.as_deref().unwrap_or_default();
        let document = document_of(request);
        let mut is_feature = false;
        for (server, answers) in self.answers.iter().enumerate().skip(first) {
            if let Answers::Features {
                methods, documents, ..
            } = answers
                && methods.contains(&method)
            {
                is_feature = true;
                if documents(method, document.as_deref()) {
                    return Some(server);
                }
            }
        }
        (first == 0 && !is_feature).then_some(0)
    }

    /// Every running feature server that answers `request` on its document.
    fn servers_of(&self, request: &Message) -> Vec<usize> {
        let method = request.method.as_deref().unwrap_or_default();
        let document = document_of(request);
        (self.answers.iter().enumerate())
            .filter(|(server, answers)| {
                self.servers[*server].is_some()
                    && matches!(answers, Answers::Features { methods, documents, .. }
                        if methods.contains(&method)
                            && documents(method, document.as_deref()))
            })
            .map(|(server, _)| server)
            .collect()
    }

    fn ask_every_server(&mut self, editor_id: &Id, message: &Message) {
        let running: Vec<usize> = (0..self.servers.len())
            .filter(|&server| self.servers[server].is_some())
            .collect();
        self.ask_servers(editor_id, message, &running, Combined::Lent);
    }

    /// Sends the editor's request `editor_id` to each of `servers`, to answer it once they all
    /// have.
    fn ask_servers(
        &mut self,
        editor_id: &Id,
        message: &Message,
        servers: &[usize],
        combined: Combined,
    ) {
        let key = self.fresh();
        self.shared.insert(
            key,
            Shared {
                editor_id: editor_id.clone(),
                combined,
                waiting: servers.len(),
                answers: (0..self.servers.len()).map(|_| None).collect(),
            },
        );
        for &server in servers {
            let id = Id::Number(self.fresh());
            self.requests
                .insert((server, id.clone()), Asked::Shared(key));
            // The editor's cancellation reaches the first; the others' answers still count.
            self.by_editor
                .entry(editor_id.clone())
                .or_insert_with(|| (server, id.clone()));
            let mut request = message.clone();
            request.id = Some(id);
            self.send(server, request);
        }
        self.answered(key, 0, None);
    }

    /// Counts the answer of `server`, `None` from a server that stopped, to the request every
    /// server answers, and answers the editor after the last.
    fn answered(&mut self, key: i64, server: usize, answer: Option<Message>) {
        let Some(shared) = self.shared.get_mut(&key) else {
            return;
        };
        if answer.is_some() {
            shared.waiting -= 1;
            shared.answers[server] = answer;
        }
        if shared.waiting > 0 {
            return;
        }
        let Some(shared) = self.shared.remove(&key) else {
            return;
        };
        self.by_editor.remove(&shared.editor_id);
        if let Combined::Joined(shape) = shared.combined {
            // With no list from any server, the answer is `null`, which still answers.
            let mut answer = Message::empty(shared.editor_id);
            answer.result = joined(shared.answers.into_iter().flatten(), shape).or(answer.result);
            self.to_editor(answer);
            return;
        }
        let stopped = format!("rsvelte's {} server stopped", self.names[0]);
        let mut answers = shared.answers.into_iter();
        let mut answer = (answers.next().flatten())
            .unwrap_or_else(|| Message::error(shared.editor_id.clone(), -32603, &stopped));
        for (lent, server) in answers.zip(&self.answers[1..]) {
            if let (Some(lent), Answers::Features { capabilities, .. }) = (lent, server) {
                answer.result = lend(
                    answer.result.as_deref(),
                    lent.result.as_deref(),
                    capabilities,
                )
                .or(answer.result);
            }
        }
        answer.id = Some(shared.editor_id);
        self.to_editor(answer);
    }

    fn on_server(&mut self, server: usize, mut message: Message) {
        if message.is_response() {
            match message
                .id
                .take()
                .and_then(|id| self.requests.remove(&(server, id)))
            {
                Some(Asked::Alone(editor_id, then)) => {
                    let unanswered = message.error.is_none()
                        && message
                            .result
                            .as_deref()
                            .is_none_or(|result| result.get() == "null");
                    let next = (then.filter(|_| unanswered))
                        .and_then(|request| Some((self.server_of(&request, server + 1)?, request)));
                    if let Some((next, request)) = next {
                        self.ask(next, editor_id, request);
                        return;
                    }
                    self.by_editor.remove(&editor_id);
                    message.id = Some(editor_id);
                    self.to_editor(message);
                }
                Some(Asked::Shared(key)) => self.answered(key, server, Some(message)),
                None => {}
            }
            return;
        }
        if let Some(id) = message.id.take() {
            let editor_id = Id::Number(self.fresh());
            self.server_requests.insert(editor_id.clone(), (server, id));
            message.id = Some(editor_id);
        } else if message.method.as_deref() == Some("$/cancelRequest") {
            let asked = cancelled(&message).map(|id| (server, id));
            let Some(editor_id) = (self.server_requests.iter())
                .find(|(_, request)| Some(*request) == asked.as_ref())
                .map(|(editor_id, _)| editor_id.clone())
            else {
                return;
            };
            message.parameters = cancellation(&editor_id);
        } else if message.method.as_deref() == Some("textDocument/publishDiagnostics") {
            // One it cannot read is the editor's to reject.
            if let Some(parameters) = self.published(server, message.parameters.as_deref()) {
                message.parameters = Some(parameters);
            }
        }
        self.to_editor(message);
    }

    /// The parameters that publish every server's diagnostics of the document that `parameters` of
    /// `server` publish.
    fn published(&mut self, server: usize, parameters: Option<&RawValue>) -> Option<Box<RawValue>> {
        #[derive(Deserialize)]
        struct Published {
            uri: String,
            version: Option<i64>,
            diagnostics: Vec<Box<RawValue>>,
        }
        let published: Published = serde_json::from_str(parameters?.get()).ok()?;
        let key = (server, published.uri);
        if published.diagnostics.is_empty() {
            self.published.remove(&key);
        } else {
            self.published.insert(key.clone(), published.diagnostics);
        }
        let uri = key.1;
        let every: Vec<&RawValue> = (0..self.servers.len())
            .filter_map(|of| self.published.get(&(of, uri.clone())))
            .flatten()
            .map(AsRef::as_ref)
            .collect();
        let mut parameters = format!(
            r#"{{"uri":{},"diagnostics":{}"#,
            serde_json::to_string(&uri).ok()?,
            serde_json::to_string(&distinct(every)).ok()?,
        );
        if let Some(version) = published.version {
            write!(parameters, r#","version":{version}"#).ok()?;
        }
        parameters.push('}');
        RawValue::from_string(parameters).ok()
    }

    /// Answers what `server` left unanswered; whether a server still runs.
    fn closed(&mut self, server: usize) -> bool {
        self.servers[server] = None;
        self.open -= 1;
        let unanswered: Vec<_> = (self.requests.keys())
            .filter(|(of, _)| *of == server)
            .cloned()
            .collect();
        let stopped = format!("rsvelte's {} server stopped", self.names[server]);
        for key in unanswered {
            match self.requests.remove(&key) {
                Some(Asked::Alone(editor_id, _)) => {
                    self.by_editor.remove(&editor_id);
                    // The protocol's InternalError.
                    self.to_editor(Message::error(editor_id, -32603, &stopped));
                }
                Some(Asked::Shared(shared)) => {
                    if let Some(entry) = self.shared.get_mut(&shared) {
                        entry.waiting -= 1;
                    }
                    self.answered(shared, server, None);
                }
                None => {}
            }
        }
        self.server_requests.retain(|_, (of, _)| *of != server);
        self.open > 0
    }

    /// A queue closes only once its writer stopped, so what is sent to it then is not wanted.
    fn send(&self, server: usize, message: Message) {
        if let Some(Some(input)) = self.servers.get(server) {
            drop(input.send(message));
        }
    }

    fn to_editor(&self, message: Message) {
        drop(self.editor.send(message));
    }
}

/// Sends each message of `input` as `event`, then `end`. A message that does not decode is
/// dropped, so the next one is still read.
async fn read_all(
    input: impl AsyncRead + Unpin,
    events: mpsc::UnboundedSender<Event>,
    event: impl Fn(Message) -> Event,
    end: Event,
) {
    let mut input = BufReader::new(input);
    while let Ok(Some(body)) = rpc::read(&mut input).await {
        match serde_json::from_slice::<Message>(&body) {
            Ok(message) => {
                if events.send(event(message)).is_err() {
                    return;
                }
            }
            Err(error) => eprintln!("rsvelte lsp: a message that does not decode: {error}"),
        }
    }
    drop(events.send(end));
}

mod messages;

#[cfg(test)]
mod tests;
