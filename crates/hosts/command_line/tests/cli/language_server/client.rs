//! An editor's side of the protocol, for the tests of `rsvelte lsp`.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// Long enough for a debug build that starts a `node` for nothing; a hang fails rather than waits.
const PATIENCE: Duration = Duration::from_secs(60);

/// An editor's end of a running `rsvelte lsp`.
pub(crate) struct Client {
    child: Child,
    input: ChildStdin,
    messages: Receiver<Value>,
    next: u64,
    /// Notifications read while waiting for a response.
    notifications: Vec<Value>,
    /// The editor's settings by their section, which it answers `workspace/configuration` with.
    pub(crate) settings: Value,
    /// The methods of the server's requests answered while waiting for something else.
    answered: Vec<String>,
    /// The sections of the settings the server has asked for and no test has waited for.
    sections: Vec<String>,
}

impl Client {
    /// Starts the server in `root` and initializes it with `root` as the workspace folder. `pull`:
    /// the client asks for diagnostics, else the server publishes them.
    pub(crate) fn start(root: &Path, pull: bool) -> (Self, Value) {
        Self::start_with(root, pull, &[])
    }

    /// [`Self::start`], with `arguments` after `lsp --stdio`.
    pub(crate) fn start_with(root: &Path, pull: bool, arguments: &[&str]) -> (Self, Value) {
        Self::launch(None, root, pull, arguments, None, &Value::Null, json!({}))
    }

    /// [`Self::start`] for a server whose temporary directory is `temporary`.
    pub(crate) fn start_in(temporary: &Path, root: &Path) -> Self {
        let options = &Value::Null;
        Self::launch(Some(temporary), root, false, &[], None, options, json!({})).0
    }

    /// [`Self::start`] for an editor that tells the server its `settings` by their section.
    pub(crate) fn configured(root: &Path, settings: Value) -> (Self, Value) {
        Self::launch(
            None,
            root,
            false,
            &[],
            Some(settings),
            &Value::Null,
            json!({}),
        )
    }

    /// [`Self::configured`], with the initialization `options` the editor gives the server.
    pub(crate) fn configured_with(root: &Path, settings: Value, options: &Value) -> (Self, Value) {
        Self::launch(None, root, false, &[], Some(settings), options, json!({}))
    }

    /// [`Self::start`] for an editor with `capabilities` beside the usual ones.
    pub(crate) fn capable(root: &Path, capabilities: Value) -> Self {
        Self::launch(None, root, false, &[], None, &Value::Null, capabilities).0
    }

    fn launch(
        temporary: Option<&Path>,
        root: &Path,
        pull: bool,
        arguments: &[&str],
        settings: Option<Value>,
        options: &Value,
        more: Value,
    ) -> (Self, Value) {
        let configures = settings.is_some();
        let mut command = Command::new(env!("CARGO_BIN_EXE_rsvelte"));
        if let Some(temporary) = temporary {
            // Windows reads the second.
            command.env("TMPDIR", temporary).env("TMP", temporary);
        }
        let mut child = command
            .args(["lsp", "--stdio"])
            .args(arguments)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start rsvelte lsp");
        let input = child.stdin.take().expect("stdin");
        let mut output = BufReader::new(child.stdout.take().expect("stdout"));
        let (send, messages) = channel();
        std::thread::spawn(move || {
            while let Some(message) = read_message(&mut output) {
                if send.send(message).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            input,
            messages,
            next: 0,
            notifications: Vec::new(),
            settings: settings.unwrap_or_default(),
            answered: Vec::new(),
            sections: Vec::new(),
        };
        let diagnostics = if pull {
            json!({
                "textDocument": { "diagnostic": {} },
                "workspace": { "diagnostics": { "refreshSupport": true } },
            })
        } else {
            json!({})
        };
        let mut capabilities =
            json!({ "workspace": { "applyEdit": true, "workspaceFolders": true } });
        merge(&mut capabilities, diagnostics);
        merge(&mut capabilities, more);
        // The checker colors only the kinds of names the editor lists.
        capabilities["textDocument"]["semanticTokens"] = json!({
            "requests": { "full": true, "range": true },
            "formats": ["relative"],
            "tokenTypes": ["variable", "parameter", "property", "function"],
            "tokenModifiers": ["declaration", "readonly"],
        });
        if configures {
            capabilities["workspace"]["configuration"] = json!(true);
            capabilities["workspace"]["inlayHint"] = json!({ "refreshSupport": true });
        }
        let uri = uri(root);
        let initialized = client.request(
            "initialize",
            &json!({
                "processId": null,
                "rootUri": uri,
                "capabilities": capabilities,
                "workspaceFolders": [{ "uri": uri, "name": "root" }],
                "initializationOptions": options,
            }),
        );
        client.notify("initialized", &json!({}));
        (client, initialized)
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
        self.input.flush().expect("flush");
    }

    pub(crate) fn notify(&mut self, method: &str, parameters: &Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": parameters }));
    }

    /// The result of `method`, answering the server's own requests on the way.
    pub(crate) fn request(&mut self, method: &str, parameters: &Value) -> Value {
        let message = self.response(method, parameters);
        assert!(message.get("error").is_none(), "{method}: {message}");
        // A client rejects a response without one, `null` as for `shutdown` too.
        let result = message.get("result");
        result
            .unwrap_or_else(|| panic!("{method}: {message}"))
            .clone()
    }

    /// The error the server answers `method` with.
    pub(crate) fn refused(&mut self, method: &str, parameters: &Value) -> Value {
        let message = self.response(method, parameters);
        let error = message.get("error");
        error
            .unwrap_or_else(|| panic!("{method}: {message}"))
            .clone()
    }

    fn response(&mut self, method: &str, parameters: &Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": parameters }));
        loop {
            let message = self.receive();
            if message.get("id") == Some(&json!(id)) && message.get("method").is_none() {
                return message;
            }
            self.answer_or_keep(message);
        }
    }

    /// The `params` of the next notification `method`.
    pub(crate) fn notification(&mut self, method: &str) -> Value {
        if let Some(i) = self
            .notifications
            .iter()
            .position(|n| n["method"] == method)
        {
            return self.notifications.remove(i)["params"].clone();
        }
        loop {
            let message = self.receive();
            if message["method"] == method && message.get("id").is_none() {
                return message["params"].clone();
            }
            self.answer_or_keep(message);
        }
    }

    /// Waits until the server has sent the request `method`, which the client answers.
    pub(crate) fn requested(&mut self, method: &str) {
        if let Some(i) = self.answered.iter().position(|m| m == method) {
            self.answered.remove(i);
            return;
        }
        loop {
            let message = self.receive();
            let asked = message["method"] == method && message.get("id").is_some();
            self.answer_or_keep(message);
            if asked {
                self.answered.pop();
                return;
            }
        }
    }

    /// Waits until the server has asked for the settings of `section`, which the client answers.
    pub(crate) fn asked_for(&mut self, section: &str) {
        loop {
            if let Some(i) = self.sections.iter().position(|s| s == section) {
                self.sections.remove(i);
                return;
            }
            let message = self.receive();
            self.answer_or_keep(message);
        }
    }

    fn receive(&self) -> Value {
        match self.messages.recv_timeout(PATIENCE) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => panic!("no message from rsvelte lsp"),
            Err(RecvTimeoutError::Disconnected) => panic!("rsvelte lsp exited"),
        }
    }

    /// Answers a request of the server, as VS Code does, or keeps a notification for later.
    fn answer_or_keep(&mut self, message: Value) {
        match (message.get("id"), message.get("method")) {
            (Some(id), Some(method)) => {
                let result = if method == "workspace/configuration" {
                    let items = message["params"]["items"].as_array().cloned();
                    let section = |item: Value| {
                        let section = item["section"].as_str().unwrap_or_default();
                        self.sections.push(section.to_owned());
                        self.settings.get(section).cloned().unwrap_or_default()
                    };
                    Value::Array(items.unwrap_or_default().into_iter().map(section).collect())
                } else {
                    Value::Null
                };
                let id = id.clone();
                self.answered
                    .push(method.as_str().unwrap_or_default().to_owned());
                self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
            }
            (None, Some(_)) => self.notifications.push(message),
            _ => panic!("an answer to no request: {message}"),
        }
    }

    pub(crate) fn open(&mut self, path: &Path, text: &str) {
        self.notify(
            "textDocument/didOpen",
            &json!({ "textDocument": {
                "uri": uri(path), "languageId": "svelte", "version": 1, "text": text,
            } }),
        );
    }

    /// Shuts the server down as an editor does, and returns its exit code.
    pub(crate) fn exit(mut self) -> Option<i32> {
        self.request("shutdown", &Value::Null);
        self.notify("exit", &Value::Null);
        let status = self.child.wait().expect("wait for rsvelte lsp");
        status.code()
    }
}

fn read_message(output: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if output.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            length = value.parse().ok();
        }
    }
    let mut body = vec![0; length?];
    output.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn merge(into: &mut Value, from: Value) {
    if let (Value::Object(into), Value::Object(from)) = (into, from) {
        into.extend(from);
    }
}

pub(crate) fn uri(path: &Path) -> String {
    // A Windows path needs its drive after a slash and its separators turned.
    let uri = oxc_language_server::uri_utils::file_path_to_uri(path).expect("an absolute path");
    uri.as_str().to_owned()
}
