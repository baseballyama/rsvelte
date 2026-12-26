//! oxlint's JS plugins (`jsPlugins`), run by oxlint's own JavaScript in a Node.js process, so that
//! the command, the addon and the language server run them alike.

use std::alloc::Layout;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use oxc_allocator::Allocator;
use oxc_allocator::fixed_size::BUFFER_SIZE;
use oxc_linter::{ExternalLinter, HostPlugin, LintFileFailure, LintFileOutput, LoadPluginResult};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

const SERVER: &str = include_str!("javascript_plugins/server.js");

/// oxlint's JavaScript, bundled by `node tools/oxc-fork/oxc-fork.ts js-plugins`.
const OXLINT: &str = include_str!("../../../vendor/oxlint-js-plugins.js");

/// oxlint's interface to the JS plugins. Node.js starts when a configuration first names one.
/// `host` is the plugin registered before them, whose rules oxlint numbers first.
pub(crate) fn external_linter(host: &HostPlugin) -> ExternalLinter {
    let plugins = Arc::new(JavaScriptPlugins(Mutex::new(Session {
        host: host.name.clone(),
        host_rules: host.rules.len(),
        server: None,
        configured: HashMap::new(),
    })));
    let loader = Arc::clone(&plugins);
    let configurer = Arc::clone(&plugins);
    let linter = Arc::clone(&plugins);
    ExternalLinter::new(
        Arc::new(Box::new(move |url, name, alias, workspace| {
            loader.load(&url, name.as_deref(), alias, workspace.as_deref())
        })),
        Arc::new(Box::new(move |options| configurer.configure(&options))),
        Arc::new(Box::new(
            move |path, rules, options, settings, globals, timings, workspace, arena| {
                let request = Request::Lint {
                    path: &path,
                    rules: &rules,
                    options: &options,
                    settings: &settings,
                    globals: &globals,
                    timings,
                    workspace: workspace.as_deref(),
                };
                linter.lint(&request, arena)
            },
        )),
        Arc::new(Box::new(move |workspace| {
            plugins.session().configured.remove(&Some(workspace));
            Ok(())
        })),
        Arc::new(Box::new(|_| Ok(()))),
    )
}

struct JavaScriptPlugins(Mutex<Session>);

/// What oxlint's JavaScript returns: its result, or the message of what a plugin threw.
#[derive(Deserialize)]
enum Outcome<T, E> {
    Success(T),
    Failure(E),
}

impl JavaScriptPlugins {
    fn session(&self) -> MutexGuard<'_, Session> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn load(
        &self,
        url: &str,
        name: Option<&str>,
        alias: bool,
        workspace: Option<&str>,
    ) -> Result<LoadPluginResult, String> {
        let request = Request::Load {
            url,
            name,
            alias,
            workspace,
        };
        let answer = self.session().configure(workspace, &request)?;
        match decode(&answer)? {
            Outcome::Success(plugin) => Ok(plugin),
            Outcome::Failure(message) => Err(message),
        }
    }

    fn configure(&self, options: &str) -> Result<(), String> {
        /// The member of oxlint's options that names their workspace.
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Options {
            workspace_uri: Option<String>,
        }
        let Options { workspace_uri } = decode(options.as_bytes())?;
        let request = Request::Configure { options };
        let answer = (self.session()).configure(workspace_uri.as_deref(), &request)?;
        decode::<Option<String>>(&answer)?.map_or(Ok(()), Err)
    }

    fn lint(
        &self,
        request: &Request<'_>,
        arena: &Allocator,
    ) -> Result<LintFileOutput, LintFileFailure> {
        let answer = self.session().ask(&request.json(), used(arena))?;
        match decode(&answer)? {
            None => Ok(LintFileOutput::default()),
            Some(Outcome::Success(output)) => Ok(output),
            Some(Outcome::Failure(failure)) => Err(failure),
        }
    }
}

/// Reads what oxlint's JavaScript answered, which holds values the plugins chose.
fn decode<T: DeserializeOwned>(answer: &[u8]) -> Result<T, String> {
    serde_json::from_slice(answer)
        .map_err(|error| format!("a JS plugin gave a value that oxlint does not take: {error}"))
}

/// The part of `arena` that holds the tree, up to the end of the memory oxlint's JavaScript reads.
#[expect(
    unsafe_code,
    reason = "oxlint shares the arena's memory with its JavaScript"
)]
fn used(arena: &Allocator) -> &[u8] {
    // The arena grows downwards, so its newest allocation starts the used part.
    let start = arena.alloc_layout(Layout::new::<u8>());
    // SAFETY: oxlint makes the arenas it gives an `ExternalLinter` with
    // `Allocator::new_fixed_size`.
    let block = unsafe { arena.fixed_size_block_ptr() };
    let length = BUFFER_SIZE - (start.addr().get() - block.addr().get());
    // SAFETY: `start` is in the block, whose first `BUFFER_SIZE` bytes end after it, everything
    // from the newest allocation on is committed, and oxlint waits for the answer before it writes
    // again.
    unsafe { std::slice::from_raw_parts(start.as_ptr(), length) }
}

/// The JS plugins and options the configurations name, in a process that can end at any time: a
/// plugin may exit, or leave an error unhandled.
struct Session {
    host: String,
    host_rules: usize,
    server: Option<Server>,
    /// The requests that set up each workspace, with their answers. `None` is the command's only
    /// workspace.
    configured: HashMap<Option<String>, Vec<Exchange>>,
}

struct Exchange {
    request: Vec<u8>,
    answer: Vec<u8>,
}

impl Session {
    /// Asks what a new process is asked again.
    fn configure(
        &mut self,
        workspace: Option<&str>,
        request: &Request<'_>,
    ) -> Result<Vec<u8>, String> {
        let key = workspace.map(str::to_owned);
        if !self.configured.contains_key(&key) {
            let request = Request::Workspace { workspace }.json();
            let answer = self.ask(&request, &[])?;
            (self.configured).insert(key.clone(), vec![Exchange { request, answer }]);
        }
        let request = request.json();
        let answer = self.ask(&request, &[])?;
        self.configured.entry(key).or_default().push(Exchange {
            request,
            answer: answer.clone(),
        });
        Ok(answer)
    }

    /// The answer of the process, which starts if none runs. One that fails to answer is given up.
    fn ask(&mut self, request: &[u8], bytes: &[u8]) -> Result<Vec<u8>, String> {
        let mut server = self.server.take().map_or_else(|| self.start(), Ok)?;
        let answer = server.exchange(request, bytes).map_err(|error| {
            format!("the Node.js process that runs JS plugins ended without an answer: {error}")
        })?;
        self.server = Some(server);
        Ok(answer)
    }

    fn start(&self) -> Result<Server, String> {
        let failed = |error| format!("JS plugins did not start in Node.js: {error}");
        let mut server = Server::spawn().map_err(|e| format!("JS plugins need `node`: {e}"))?;
        let request = Request::Start {
            name: &self.host,
            rules: self.host_rules,
            length: BUFFER_SIZE,
        };
        (server.exchange(&request.json(), OXLINT.as_bytes())).map_err(failed)?;
        for Exchange { request, answer } in self.configured.values().flatten() {
            // oxlint knows each rule by its place among those the first process loaded.
            if server.exchange(request, &[]).map_err(failed)? != *answer {
                return Err("a JS plugin has changed since the configuration was read".to_owned());
            }
        }
        Ok(server)
    }
}

/// What `server.js` is asked.
#[derive(Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
enum Request<'a> {
    Start {
        name: &'a str,
        rules: usize,
        length: usize,
    },
    Workspace {
        workspace: Option<&'a str>,
    },
    Load {
        url: &'a str,
        name: Option<&'a str>,
        alias: bool,
        workspace: Option<&'a str>,
    },
    Configure {
        options: &'a str,
    },
    Lint {
        path: &'a str,
        rules: &'a [u32],
        options: &'a [u32],
        settings: &'a str,
        globals: &'a str,
        timings: bool,
        workspace: Option<&'a str>,
    },
}

impl Request<'_> {
    fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a request is strings and numbers")
    }
}

/// The byte before each answer. No UTF-8 text has it, so what a plugin or a program it runs writes
/// to the same output does not read as an answer.
const ANSWER: u8 = 0xFF;

/// The Node.js process, which lints one file at a time.
struct Server {
    child: Child,
    /// `None` once closed, which ends the process.
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Server {
    fn spawn() -> io::Result<Self> {
        let mut child = Command::new("node")
            .args(["--input-type=module", "--eval", SERVER])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().expect("stdout is piped")),
            child,
        })
    }

    fn exchange(&mut self, request: &[u8], bytes: &[u8]) -> io::Result<Vec<u8>> {
        let length = |part: &[u8]| u32::try_from(part.len()).map_err(io::Error::other);
        let mut head = [0; 8];
        head[..4].copy_from_slice(&length(request)?.to_le_bytes());
        head[4..].copy_from_slice(&length(bytes)?.to_le_bytes());
        let input = (self.input.as_mut()).expect("only dropping the server closes its input");
        for part in [&head, request, bytes] {
            input.write_all(part)?;
        }
        let mut printed = Vec::new();
        self.output.read_until(ANSWER, &mut printed)?;
        let answered = printed.pop_if(|last| *last == ANSWER).is_some();
        io::stderr().write_all(&printed)?;
        if !answered {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut length = [0; 4];
        self.output.read_exact(&mut length)?;
        let mut answer = vec![0; u32::from_le_bytes(length) as usize];
        self.output.read_exact(&mut answer)?;
        Ok(answer)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.input.take());
        drop(self.child.wait());
    }
}
