//! The crate's integration tests, in one binary. `fixtures` and `corpus` keep their own, because
//! each has its own harness.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

mod arguments;
mod check_document;
mod combined;
mod configuration;
mod custom_renderer;
mod documents;
mod eslint_plugin;
mod format;
mod format_options;
mod format_tailwind;
mod held;
mod language_server;
mod language_server_completion;
mod language_server_fixes;
mod language_server_imports;
mod language_server_plugins;
mod language_server_snippets;
mod language_server_stop;
mod language_server_svelte;
mod language_server_sveltekit;
mod language_server_symbols;
mod language_server_syntax;
mod language_server_tags;
mod language_server_typecheck;
mod language_server_typescript;
mod language_server_typescript_files;
mod language_server_typescript_types;
mod lint;
mod lint_globals;
mod lint_javascript_plugins;
mod project_check;
mod release;
mod svelte_kit;
mod tool_plugins;
mod typecheck;
mod typecheck_ambient_modules;
mod typecheck_checker;
mod typecheck_compiler;
mod typecheck_component_values;
mod typecheck_config_dir;
mod typecheck_content_mappers;
mod typecheck_declarations;
mod typecheck_declared_components;
mod typecheck_each;
mod typecheck_events;
// Only outside Windows can a file name hold a `\`.
#[cfg(unix)]
mod typecheck_file_names;
mod typecheck_generics;
mod typecheck_instantiation;
mod typecheck_javascript;
mod typecheck_line_ends;
mod typecheck_linked_packages;
mod typecheck_notes;
mod typecheck_props;
mod typecheck_rejected;
mod typecheck_slot_attribute;
mod typecheck_slot_characters;
mod typecheck_slot_props;
mod typecheck_slots;
mod typecheck_stores;
mod typecheck_stylesheet;
mod typecheck_untyped;
mod typecheck_untyped_imports;
mod typecheck_untyped_packages;
mod typecheck_vue;
mod unit_names;

/// The variables, of those `apps/oxlint/src` and `crates/oxc_diagnostics/src` read at the oxc fork
/// revision 052d1134d7, that change oxlint's default report when its output is piped, as the tests
/// pipe it. `CI` and `FORCE_COLOR` colour it
/// (`crates/oxc_diagnostics/src/handlers/theme.rs`), and `TERMINAL_EMULATOR` changes how it prints
/// a path (`crates/oxc_diagnostics/src/service.rs`). In a release build only, `GITHUB_ACTIONS`
/// picks the `github` format (`default_output_format` in `apps/oxlint/src/command/lint.rs`) and
/// the rest pick the `agent` format (`apps/oxlint/src/agent_detection.rs`, which also reads
/// [`AGENT_PATH_SEGMENTS`] in `PATH`). `NO_COLOR` is left out: oxlint reads it only for a
/// terminal or for `--format stylish`.
const REPORT_VARIABLES: [&str; 18] = [
    "CI",
    "FORCE_COLOR",
    "TERMINAL_EMULATOR",
    "GITHUB_ACTIONS",
    "AI_AGENT",
    "CLAUDECODE",
    "CLAUDE_CODE",
    "REPL_ID",
    "GEMINI_CLI",
    "CODEX_SANDBOX",
    "CODEX_THREAD_ID",
    "COPILOT_CLI",
    "OPENCODE",
    "JUNIE_DATA",
    "JUNIE_SHIM_PATH",
    "EDITOR",
    "CURSOR_AGENT",
    "TERM_PROGRAM",
];

/// A `PATH` entry holding either tells oxlint that the Pi agent runs it.
const AGENT_PATH_SEGMENTS: [&str; 2] = [".pi/agent", ".pi\\agent"];

/// `rsvelte`, to be run in `directory`, whose lint report does not depend on where the tests run.
fn rsvelte(directory: impl AsRef<Path>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rsvelte"));
    command.current_dir(directory);
    for variable in REPORT_VARIABLES {
        command.env_remove(variable);
    }
    if let Some(path) = std::env::var_os("PATH") {
        let kept = std::env::split_paths(&path).filter(|entry| {
            let entry = entry.to_string_lossy();
            !AGENT_PATH_SEGMENTS
                .iter()
                .any(|segment| entry.contains(segment))
        });
        command.env(
            "PATH",
            std::env::join_paths(kept).expect("PATH entries rejoin"),
        );
    }
    command
}

/// `rsvelte-dev`, to be run in `directory`.
fn rsvelte_dev(directory: impl AsRef<Path>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rsvelte-dev"));
    command.current_dir(directory);
    command
}

/// `vite-plus` as a project installs it, whose `loadUserConfig` answers with the fields asked for.
const VITE_PLUS: [(&str, &str); 2] = [
    (
        "node_modules/vite-plus/package.json",
        r#"{ "type": "module", "exports": { "./config": { "default": "./config.js" } } }"#,
    ),
    (
        "node_modules/vite-plus/config.js",
        concat!(
            "import { pathToFileURL } from 'node:url';\n",
            "export async function loadUserConfig({ configFile, fields }) {\n",
            "\tconst { default: all } = await import(pathToFileURL(configFile).href);\n",
            "\tconst asked = Object.entries(all).filter(([name]) => fields.includes(name));\n",
            "\treturn { config: Object.fromEntries(asked) };\n",
            "}\n",
        ),
    ),
];

/// A directory of its own below the temporary directory, holding `files`, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "rsvelte-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        drop(std::fs::remove_dir_all(&root));
        std::fs::create_dir_all(&root).expect("test directory");
        for (file, text) in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().expect("a file has a directory"))
                .expect("test directory");
            std::fs::write(path, text).expect("test file");
        }
        // The temporary directory can be a symbolic link, and the commands print resolved paths.
        Self(rsvelte_kernel::source::paths::canonicalize(&root).expect("test directory"))
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A panic here, while a failed test unwinds, would abort every test of the binary.
        drop(std::fs::remove_dir_all(&self.0));
    }
}
