//! `rsvelte`, the command people install: `lint`, `format` and `typecheck` over the Svelte and
//! TypeScript files of a project, and `typecheck` also over its Vue files.

use std::path::PathBuf;
use std::process::ExitCode;

use rsvelte_kernel::performance::stack;
use rsvelte_plugin_interface::{Extension, Selection};

use crate::commands::typecheck;
use crate::{Installation, configuration, configured_registry, usage};

mod check_document;
pub use check_document::check_document;
mod combined;
mod format;
pub use format::format_document;
mod help;
mod host_lint;
pub use host_lint::lint_document;
mod language_server;
mod node_configuration;
mod version;

/// The plugins `rsvelte` installs for `typecheck`, in installation order.
static EXTENSIONS: &[&Extension] = &[
    &rsvelte_typescript_check::EXTENSION,
    &rsvelte_svelte_typescript_projection::EXTENSION,
    &rsvelte_svelte_check::EXTENSION,
    &rsvelte_vue_check::EXTENSION,
];

/// The tasks of `typecheck`.
const TYPECHECK: &[&str] = &["ts.check/default"];

/// The plugins `typecheck` runs with their defaults when nothing configures them, so that a
/// project needs no configuration.
const TYPECHECK_DEFAULTS: &[&str] = &["typescript.check", "svelte.check", "vue.check"];

/// Each command but `format` and `lint`, which take oxfmt's and oxlint's arguments: its name, its
/// tasks and its guide.
const COMMANDS: &[(&str, &[&str], &str)] = &[
    ("typecheck", TYPECHECK, help::TYPECHECK),
    ("lsp", &[], help::LSP),
    ("version", &[], help::VERSION),
];

/// The tasks and the guide of the command `name`, or the error of a name that is none.
fn command(name: &str) -> Result<(&'static [&'static str], &'static str), ExitCode> {
    (COMMANDS.iter())
        .find(|&&(command, ..)| command == name)
        .map(|&(_, tasks, guide)| (tasks, guide))
        .ok_or_else(|| usage(&format!("unknown command `{name}`; see `rsvelte --help`")))
}

/// `rsvelte`.
pub fn release() -> ExitCode {
    run(&std::env::args().skip(1).collect::<Vec<_>>())
}

/// `rsvelte` with `arguments`, for a host that runs it inside its own process, such as Node.js,
/// and installs the other programs in `programs`.
pub fn release_with(arguments: &[String], programs: PathBuf) -> ExitCode {
    install_programs(programs);
    run(arguments)
}

/// Names the directory of the programs a release installs, for a host that is not the command.
/// A second call in the same process keeps the first directory, which names the same install.
pub fn install_programs(programs: PathBuf) {
    crate::PROGRAMS.get_or_init(|| Some(programs));
}

fn run(arguments: &[String]) -> ExitCode {
    // `format` or `lint` alone takes oxfmt's or oxlint's arguments; followed by a command,
    // rsvelte's.
    if let Some((command @ ("format" | "lint"), rest)) =
        arguments.split_first().map(|(c, r)| (c.as_str(), r))
        && !rest
            .first()
            .is_some_and(|next| combined::COMBINABLE.contains(&next.as_str()))
    {
        if command == "lint" {
            return host_lint::lint(rest);
        }
        return format::format(rest);
    }
    if let Some(("lsp", rest)) = arguments.split_first().map(|(c, r)| (c.as_str(), r)) {
        return language_server::language_server(rest);
    }
    let mut config = configuration::Options::default();
    let mut positional = Vec::new();
    let (mut help, mut version, mut check, mut fail_on_warnings) = (false, false, false, false);
    let mut mistake = None;
    let mut it = arguments.iter();
    while let Some(argument) = it.next() {
        match argument.as_str() {
            "-h" | "--help" => help = true,
            "-V" | "--version" => version = true,
            "--check" => check = true,
            "--fail-on-warnings" => fail_on_warnings = true,
            name if configuration::Options::accepts(name) => match it.next() {
                Some(value) => config.argument(name, value),
                None => _ = mistake.get_or_insert_with(|| format!("{name} needs a value")),
            },
            name if name.starts_with('-') => {
                mistake
                    .get_or_insert_with(|| format!("unknown option {name}; see `rsvelte --help`"));
            }
            path => positional.push(path),
        }
    }
    // Asked for help, the user gets it even past a mistake in the other arguments.
    if help || positional.first() == Some(&"help") {
        return print_help(&positional, help);
    }
    if let Some(mistake) = mistake {
        return usage(&mistake);
    }
    if version {
        println!("rsvelte {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let commands = (positional.iter())
        .take_while(|word| combined::COMBINABLE.contains(word))
        .count();
    if check && !positional[..commands].contains(&"format") {
        return usage("--check applies to `format`");
    }
    if fail_on_warnings && !positional[..commands].contains(&"typecheck") {
        return usage("--fail-on-warnings applies to `typecheck`");
    }
    if commands >= 2 {
        let (commands, paths) = positional.split_at(commands);
        return combined::run(&config, commands, paths, check, fail_on_warnings);
    }
    let Some((&name, paths)) = positional.split_first() else {
        eprint!("{}", help::OVERVIEW);
        return ExitCode::from(2);
    };
    if name == "format" || name == "lint" {
        return usage(&format!(
            "put `{name}` first: its options are {}'s",
            if name == "format" { "oxfmt" } else { "oxlint" }
        ));
    }
    if let Err(code) = command(name) {
        return code;
    }
    if name == "typecheck" && !paths.is_empty() {
        return usage("typecheck takes no paths: it checks the files its tsconfig.json selects");
    }
    if name == "version" {
        if let Some(extra) = paths.first() {
            return usage(&format!("version takes no arguments, not `{extra}`"));
        }
        return version::version(&config);
    }
    typecheck_alone(&config, fail_on_warnings)
}

/// `typecheck`; with `fail_on_warnings`, a warning fails it as an error does.
fn typecheck_alone(config: &configuration::Options, fail_on_warnings: bool) -> ExitCode {
    let configured = crate::current_directory()
        .and_then(|here| configured_registry(config, &[], installation(TYPECHECK), &here));
    match configured {
        Ok((reg, _)) => typecheck::typecheck(&reg, TYPECHECK, fail_on_warnings),
        Err(error) => usage(&error),
    }
}

/// What `typecheck` installs to run `tasks`: the typecheck plugins with their defaults.
fn installation(tasks: &[&str]) -> Installation {
    let defaults = (TYPECHECK_DEFAULTS.iter())
        .map(|&plugin| (plugin, "{}".to_owned()))
        .collect();
    Installation {
        extensions: EXTENSIONS,
        selection: Selection::Named(tasks.iter().map(|&task| task.to_owned()).collect()),
        defaults,
        tool_versions: false,
    }
}

/// `rsvelte help [<command>]`, or `--help` with the positional arguments: the guide to the command
/// they name, else the overview. `format`'s is oxfmt's help. `flag`: `-h` or `--help` was given.
fn print_help(positional: &[&str], flag: bool) -> ExitCode {
    let guide = match positional {
        ["help"] if flag => help::HELP,
        [] | ["help"] => help::OVERVIEW,
        ["help", "help"] => help::HELP,
        ["help", _, extra, ..] => {
            return usage(&format!("help takes one command, not also `{extra}`"));
        }
        ["help", "format"] | ["format", ..] => return format::format(&["--help".to_owned()]),
        ["help", "lint"] | ["lint", ..] => return host_lint::lint(&["--help".to_owned()]),
        ["help", name] | [name, ..] => match command(name) {
            Ok((_, guide)) => guide,
            Err(code) => return code,
        },
    };
    print!("{guide}");
    ExitCode::SUCCESS
}

/// Builds rayon's global pool, where oxfmt and oxlint run each file, with workers deep enough for
/// [`stack::for_text`]. The first call in a process wins, as `rsvelte format lint` calls it twice.
fn init_global_pool(threads: Option<usize>) {
    static BUILT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        let pool = stack::pool(threads).build_global();
        pool.expect("nothing else builds rayon's global pool");
    });
}

#[cfg(test)]
mod tests;
