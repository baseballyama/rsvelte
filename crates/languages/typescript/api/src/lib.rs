//! A client for the API of native TypeScript 7.1 (`tsc --api`): one checker process, asked over
//! its stdin and stdout. Type checking and typed lint ask the same snapshot.

use std::io::{BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use rsvelte_kernel::output::structured_data::StructuredDataWriter;
use rsvelte_kernel::source::paths;
use serde::Deserialize;

/// A running `tsc --api`. Requests are serial; the process ends when the session drops.
#[derive(Debug)]
pub struct Session {
    child: Child,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
    program: String,
}

/// A program the checker built from one tsconfig, in one snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub snapshot: u64,
    pub id: ProjectId,
    /// The root files the tsconfig names, after its `files`, `include` and `exclude`.
    pub root_files: Vec<PathBuf>,
    /// `compilerOptions.paths` after `extends`, each target an absolute path.
    pub paths: Vec<(String, Vec<PathBuf>)>,
    /// Whether modules resolve as `node16` or `nodenext` do, where an ESM import gets no
    /// extension appended.
    pub node_resolution: bool,
    /// What is wrong with the tsconfig, such as an unknown option or no input files.
    pub errors: Vec<Diagnostic>,
    /// `compilerOptions.skipLibCheck`: TypeScript does not check declaration files.
    pub skip_lib_check: bool,
    /// `compilerOptions.maxNodeModuleJsDepth`: how deep in packages TypeScript loads JavaScript.
    pub node_module_javascript_depth: u32,
    /// `declaration` or `composite`: TypeScript reports what stops it from writing the
    /// declarations, even under `noEmit`.
    pub emit_declarations: bool,
}

/// What a tsconfig says, without the program of its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// What is wrong with the tsconfig, such as an unknown option or no input files.
    pub errors: Vec<Diagnostic>,
    /// `compilerOptions.skipLibCheck`: TypeScript does not check declaration files.
    pub skip_lib_check: bool,
}

/// How requests name a project: TypeScript 7.1 beta and tsrs by its `id`, later 7.1 builds by a
/// numeric `handle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectId {
    Handle(u64),
    Id(String),
}

/// What the checker reads before the disk: files by their full text, and links to directories on
/// the disk.
#[derive(Debug, Default)]
pub struct Layer {
    /// One text per path: a file added again replaces the text it had.
    pub files: std::collections::BTreeMap<PathBuf, String>,
    /// A link path, then the disk directory it reaches.
    pub links: Vec<(PathBuf, PathBuf)>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Diagnostic {
    #[serde(rename = "fileName")]
    pub file_name: Option<PathBuf>,
    #[serde(rename = "startPosition")]
    pub start_position: Option<Position>,
    #[serde(rename = "endPosition")]
    pub end_position: Option<Position>,
    pub code: u32,
    pub category: u8,
    pub text: String,
    #[serde(rename = "messageChain", default)]
    pub message_chain: Vec<Self>,
}

/// Zero-based, with the character in UTF-16 code units.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

impl Diagnostic {
    /// Whether the category is TypeScript's `DiagnosticCategory.Error`.
    #[must_use]
    pub const fn is_error(&self) -> bool {
        self.category == 1
    }

    /// The message chain, one line per link, indented two spaces per level, as
    /// `ts.flattenDiagnosticMessageText(…, "\n")` renders it.
    #[must_use]
    pub fn flattened_message(&self) -> String {
        let mut out = self.text.clone();
        flatten(&self.message_chain, 1, &mut out);
        out
    }
}

fn flatten(chain: &[Diagnostic], level: usize, out: &mut String) {
    for link in chain {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", level));
        out.push_str(&link.text);
        flatten(&link.message_chain, level + 1, out);
    }
}

/// TypeScript's `SymbolFlags.ValueModule`.
const VALUE_MODULE: u32 = 1 << 9;

#[derive(Deserialize)]
struct SymbolResponse {
    name: String,
    flags: u32,
    /// `index.kind.#file.path`, the path with the case the checker compares by.
    #[serde(rename = "valueDeclaration")]
    declaration: Option<String>,
}

impl SymbolResponse {
    /// The file of a source file's symbol, or the pattern of an ambient module's.
    fn module(&self) -> Option<PathBuf> {
        if self.flags & VALUE_MODULE == 0 {
            return None;
        }
        let name = self.name.strip_prefix('"')?.strip_suffix('"')?;
        // The name of a file's symbol leaves out its script extension, so `x.svelte.d.ts` and
        // `x.svelte` have one name; the path of its declaration does not.
        let declared = (self.declaration.as_deref())
            .and_then(|handle| handle.splitn(4, '.').nth(3))
            .map(str::to_lowercase);
        let extension = declared
            .as_deref()
            .and_then(|path| path.strip_prefix(&name.to_lowercase()))
            .unwrap_or_default();
        Some(PathBuf::from(format!("{name}{extension}")))
    }
}

#[derive(Deserialize)]
struct Snapshot {
    snapshot: u64,
    projects: Vec<ProjectResponse>,
}

#[derive(Deserialize)]
struct ProjectResponse {
    handle: Option<u64>,
    id: Option<String>,
    #[serde(rename = "configFileName")]
    config_file_name: PathBuf,
    #[serde(rename = "parsedCommandLine")]
    parsed: Option<ParsedCommandLine>,
}

#[derive(Deserialize)]
struct ParsedCommandLine {
    #[serde(rename = "fileNames", default)]
    file_names: Vec<PathBuf>,
    #[serde(default)]
    options: CompilerOptions,
    #[serde(default)]
    errors: Vec<Diagnostic>,
}

#[derive(Deserialize, Default)]
struct CompilerOptions {
    #[serde(default)]
    paths: std::collections::BTreeMap<String, Vec<String>>,
    /// What a relative `paths` target starts from.
    #[serde(rename = "pathsBasePath")]
    paths_base: Option<PathBuf>,
    /// `ModuleKind`, by its number.
    module: Option<u32>,
    /// `ModuleResolutionKind`, by its number.
    #[serde(rename = "moduleResolution")]
    module_resolution: Option<u32>,
    #[serde(rename = "skipLibCheck")]
    skip_lib_check: Option<bool>,
    #[serde(rename = "maxNodeModuleJsDepth")]
    node_module_javascript_depth: Option<u32>,
    declaration: Option<bool>,
    composite: Option<bool>,
}

impl CompilerOptions {
    /// `moduleResolution` `node16` or `nodenext`, which `module` `node16` to `nodenext` implies.
    fn node_resolution(&self) -> bool {
        self.module_resolution.map_or_else(
            || {
                self.module
                    .is_some_and(|module| (100..=199).contains(&module))
            },
            |resolution| matches!(resolution, 3 | 99),
        )
    }

    fn absolute_paths(&self) -> Vec<(String, Vec<PathBuf>)> {
        let base = self.paths_base.as_deref().unwrap_or_else(|| Path::new(""));
        self.paths
            .iter()
            .map(|(spec, targets)| (spec.clone(), targets.iter().map(|t| base.join(t)).collect()))
            .collect()
    }
}

/// Which diagnostics of a program to ask for.
#[derive(Debug, Clone, Copy)]
pub enum DiagnosticKind {
    /// Errors in the tsconfig and the options.
    Program,
    Syntactic,
    Semantic,
    /// What stops the checker from writing a file's declarations, such as a private member of an
    /// exported class expression.
    Declaration,
}

impl DiagnosticKind {
    const fn method(self) -> &'static str {
        match self {
            Self::Program => "getProgramDiagnostics",
            Self::Syntactic => "getSyntacticDiagnostics",
            Self::Semantic => "getSemanticDiagnostics",
            Self::Declaration => "getDeclarationDiagnostics",
        }
    }
}

impl Session {
    /// Starts `program arguments --api` in `directory`, with content mappers allowed to run.
    /// `arguments` start the checker, such as a script for `node`; the API mode takes no
    /// compiler options.
    ///
    /// # Errors
    /// The program cannot start, or does not answer `initialize`.
    pub fn start(program: &Path, arguments: &[String], directory: &Path) -> Result<Self, String> {
        let name = program.display().to_string();
        let mut child = Command::new(program)
            .args(arguments)
            .arg("--api")
            .arg("--cwd")
            .arg(directory)
            .arg(format!(
                "--useCaseSensitiveFileNames={}",
                case_sensitive(directory)
            ))
            .arg("--runExternalCode")
            .current_dir(directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("{name}: {e}"))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(format!("{name}: no pipes"));
        };
        let mut session = Self {
            child,
            input: BufWriter::new(input),
            output: BufReader::new(output),
            program: name,
        };
        if let Err(e) = session.request("initialize", b"null") {
            // A checker without the API mode prints its usage or errors instead of a message.
            let mut printed = Vec::new();
            drop(session.output.read_to_end(&mut printed));
            let printed = String::from_utf8_lossy(&printed);
            return Err(format!("{e}: {}", printed.trim()));
        }
        Ok(session)
    }

    /// Opens the projects of `configs` in a new snapshot, in the same order, with `layer` over
    /// the disk.
    ///
    /// # Errors
    /// The checker fails, or does not open a project for each config.
    pub fn open(&mut self, configs: &[&Path], layer: &Layer) -> Result<Vec<Project>, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object().key("openProjects").begin_array();
        for c in configs {
            w.write_string(&paths::typescript(c));
        }
        w.end_array();
        if !layer.files.is_empty() || !layer.links.is_empty() {
            w.key("fileSystem")
                .begin_object()
                .key("kind")
                .write_string("layer")
                .key("files")
                .begin_object();
            for (path, text) in &layer.files {
                w.key(&paths::typescript(path)).write_string(text);
            }
            w.end_object().key("symlinks").begin_object();
            for (link, target) in &layer.links {
                w.key(&paths::typescript(link))
                    .begin_object()
                    .key("target")
                    .write_string(&paths::typescript(target))
                    .key("host")
                    .write_boolean(true)
                    .end_object();
            }
            w.end_object().end_object();
        }
        w.end_object();
        let response = self.request("createSnapshot", w.finish().as_bytes())?;
        let snapshot: Snapshot = self.decode("createSnapshot", &response)?;
        configs
            .iter()
            .map(|c| {
                snapshot
                    .projects
                    .iter()
                    .find(|p| p.config_file_name == *c)
                    .ok_or_else(|| format!("{}: no project for {}", self.program, c.display()))
                    .and_then(|p| {
                        let id = match (p.handle, &p.id) {
                            (Some(handle), _) => ProjectId::Handle(handle),
                            (None, Some(id)) => ProjectId::Id(id.clone()),
                            (None, None) => {
                                return Err(format!(
                                    "{}: `createSnapshot` named no handle or id for {}",
                                    self.program,
                                    c.display()
                                ));
                            }
                        };
                        let default = CompilerOptions::default();
                        let options = p.parsed.as_ref().map_or(&default, |c| &c.options);
                        let (root_files, errors) = p.parsed.as_ref().map_or_else(
                            || (Vec::new(), Vec::new()),
                            |c| (c.file_names.clone(), c.errors.clone()),
                        );
                        Ok(Project {
                            snapshot: snapshot.snapshot,
                            id,
                            root_files,
                            paths: options.absolute_paths(),
                            node_resolution: options.node_resolution(),
                            errors,
                            skip_lib_check: options.skip_lib_check == Some(true),
                            // TypeScript's default.
                            node_module_javascript_depth: options
                                .node_module_javascript_depth
                                .unwrap_or(0),
                            emit_declarations: options.declaration == Some(true)
                                || options.composite == Some(true),
                        })
                    })
            })
            .collect()
    }

    /// The tsconfig `config` on the disk, as the checker reads it with what it extends. It builds
    /// no program, so no content mapper the tsconfig names runs.
    ///
    /// # Errors
    /// The checker fails or answers in an unknown shape.
    pub fn parse_config(&mut self, config: &Path) -> Result<Config, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("file")
            .write_string(&paths::typescript(config))
            .end_object();
        let method = "parseConfigFile";
        let response = self.request(method, w.finish().as_bytes())?;
        let parsed: ParsedCommandLine = self.decode(method, &response)?;
        Ok(Config {
            skip_lib_check: parsed.options.skip_lib_check == Some(true),
            errors: parsed.errors,
        })
    }

    /// `files`: `None` for every file of the program.
    ///
    /// # Errors
    /// The checker fails or answers in an unknown shape.
    pub fn diagnostics(
        &mut self,
        project: &Project,
        kind: DiagnosticKind,
        files: Option<&[&Path]>,
    ) -> Result<Vec<Diagnostic>, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(project.snapshot)
            .key("project");
        match &project.id {
            ProjectId::Handle(handle) => w.write_number(*handle),
            ProjectId::Id(id) => w.write_string(id),
        };
        if let Some(files) = files {
            w.key("files").begin_array();
            for f in files {
                w.write_string(&paths::typescript(f));
            }
            w.end_array();
        }
        w.end_object();
        let method = kind.method();
        let response = self.request(method, w.finish().as_bytes())?;
        if response.is_empty() {
            return Ok(Vec::new());
        }
        let found: Option<Vec<Diagnostic>> = self.decode(method, &response)?;
        Ok(found.unwrap_or_default())
    }

    /// Every file of the project's program, as the checker names it: the root files and every
    /// file they reach, such as an imported module or a library's declarations.
    ///
    /// # Errors
    /// The checker fails or answers in an unknown shape.
    pub fn source_file_names(&mut self, project: &Project) -> Result<Vec<PathBuf>, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(project.snapshot)
            .key("project");
        match &project.id {
            ProjectId::Handle(handle) => w.write_number(*handle),
            ProjectId::Id(id) => w.write_string(id),
        };
        w.end_object();
        let response = self.request("getSourceFileNames", w.finish().as_bytes())?;
        self.decode("getSourceFileNames", &response)
    }

    /// Whether `file` of the project's program came from a search of `node_modules`
    /// (`isSourceFileFromExternalLibrary`); `None` where the program does not hold it.
    ///
    /// # Errors
    /// The checker fails or answers in an unknown shape.
    pub fn from_external_library(
        &mut self,
        project: &Project,
        file: &Path,
    ) -> Result<Option<bool>, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Metadata {
            is_from_external_library: bool,
        }
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(project.snapshot)
            .key("project");
        match &project.id {
            ProjectId::Handle(handle) => w.write_number(*handle),
            ProjectId::Id(id) => w.write_string(id),
        };
        w.key("file").write_string(&paths::typescript(file));
        w.end_object();
        let method = "getSourceFileMetadata";
        let response = self.request(method, w.finish().as_bytes())?;
        if response.is_empty() {
            return Ok(None);
        }
        let metadata: Option<Metadata> = self.decode(method, &response)?;
        Ok(metadata.map(|m| m.is_from_external_library))
    }

    /// The module each of `positions` in `file` names, by its file name, such as the module an
    /// import's specifier resolves to; `None` where the position names no module. Positions are
    /// in UTF-16 code units.
    ///
    /// # Errors
    /// The checker fails or answers in an unknown shape.
    pub fn modules_at(
        &mut self,
        project: &Project,
        file: &Path,
        positions: &[u32],
    ) -> Result<Vec<Option<PathBuf>>, String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(project.snapshot)
            .key("project");
        match &project.id {
            ProjectId::Handle(handle) => w.write_number(*handle),
            ProjectId::Id(id) => w.write_string(id),
        };
        w.key("file").write_string(&paths::typescript(file));
        w.key("positions").begin_array();
        for &position in positions {
            w.write_number(position);
        }
        w.end_array().end_object();
        let method = "getSymbolsAtPositions";
        let response = self.request(method, w.finish().as_bytes())?;
        let symbols: Vec<Option<SymbolResponse>> = self.decode(method, &response)?;
        Ok(symbols
            .iter()
            .map(|symbol| symbol.as_ref().and_then(SymbolResponse::module))
            .collect())
    }

    /// Frees a snapshot's programs in the checker.
    ///
    /// # Errors
    /// The checker fails.
    pub fn release(&mut self, snapshot: u64) -> Result<(), String> {
        let mut w = StructuredDataWriter::new(false);
        w.begin_object()
            .key("snapshot")
            .write_number(snapshot)
            .end_object();
        self.request("release", w.finish().as_bytes()).map(drop)
    }

    fn decode<'a, T: Deserialize<'a>>(&self, method: &str, bytes: &'a [u8]) -> Result<T, String> {
        serde_json::from_slice(bytes)
            .map_err(|e| format!("{}: `{method}` answered {e}", self.program))
    }

    fn request(&mut self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        let io = |e: std::io::Error| format!("{}: `{method}`: {e}", self.program);
        transport::write(
            &mut self.input,
            transport::REQUEST,
            method.as_bytes(),
            payload,
        )
        .map_err(io)?;
        loop {
            let message = transport::read(&mut self.output).map_err(io)?;
            let same = message.method == method.as_bytes();
            match message.kind {
                transport::RESPONSE if same => return Ok(message.payload),
                transport::ERROR if same => {
                    return Err(format!(
                        "{}: `{method}`: {}",
                        self.program,
                        String::from_utf8_lossy(&message.payload)
                    ));
                }
                // No callbacks are registered, so the checker reads the file system itself.
                transport::CALL => {
                    transport::write(
                        &mut self.input,
                        transport::CALL_ERROR,
                        &message.method,
                        b"no callbacks",
                    )
                    .map_err(io)?;
                }
                kind => {
                    return Err(format!(
                        "{}: `{method}`: unexpected message {kind} for `{}`",
                        self.program,
                        String::from_utf8_lossy(&message.method)
                    ));
                }
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Best effort: the checker exits when its input closes; a kill covers one that hangs.
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// Whether the file system at `directory` tells `A` from `a`, as the TypeScript client infers it.
fn case_sensitive(directory: &Path) -> bool {
    let Some(name) = directory.to_str() else {
        return true;
    };
    let swapped: String = name
        .chars()
        .map(|c| {
            if c.is_uppercase() {
                c.to_ascii_lowercase()
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect();
    swapped == name || !Path::new(&swapped).exists()
}

mod transport;

#[cfg(test)]
mod tests;
