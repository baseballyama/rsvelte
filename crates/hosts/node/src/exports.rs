//! The functions Node.js sees.
// On a function, the expectation goes unfulfilled on the code napi-derive generates from it.
#![expect(
    clippy::needless_pass_by_value,
    reason = "a JavaScript string arrives owned"
)]
#![expect(
    clippy::too_many_arguments,
    reason = "each property of an options object costs a call into the JavaScript engine"
)]

use napi::bindgen_prelude::{AsyncTask, Either};
use napi_derive::napi;
use rsvelte_svelte_compile::{
    AskHash, CompileOptions, CssHashInput, Development, Renderer, injects_stylesheet, outcome,
};

use crate::{check, command, compiler, format, lint};

/// The version of the official compiler whose output this compiler reproduces.
#[napi]
pub const VERSION: &str = rsvelte_svelte_compile::VERSION;

/// Compiles a component into the strings of `rsvelte_svelte_compile::outcome`. `custom_renderer` is
/// the module its elements are created with, or `true` where only other components have one.
///
/// # Errors
/// An option value this compiler does not take.
#[napi]
pub fn compile(
    source: String,
    filename: Option<String>,
    root_dir: Option<String>,
    generate: Option<String>,
    dev: Option<bool>,
    hmr: Option<bool>,
    preserve_whitespace: Option<bool>,
    stylesheet: Option<String>,
    custom_element: Option<bool>,
    stylesheet_hash: Option<compiler::Hash<'_>>,
    experimental_async: Option<bool>,
    custom_renderer: Option<Either<bool, String>>,
) -> napi::Result<Vec<String>> {
    let options = CompileOptions {
        generate: compiler::target(generate.as_deref()).map_err(napi::Error::from_reason)?,
        development: Development {
            dev: dev.unwrap_or(false),
            hmr: hmr.unwrap_or(false),
        },
        filename: compiler::named(filename),
        root_dir,
        preserve_whitespace: preserve_whitespace.unwrap_or(false),
        inject_stylesheet: injects_stylesheet(stylesheet.as_deref())
            .map_err(napi::Error::from_reason)?,
        css_hash: None,
        custom_element: custom_element.unwrap_or(false),
        experimental_async: experimental_async.unwrap_or(false),
        renderer: match custom_renderer {
            None | Some(Either::A(false)) => Renderer::Dom,
            Some(Either::A(true)) => Renderer::Enabled(None),
            Some(Either::B(module)) => Renderer::Enabled(Some(module)),
        },
    };
    let ask = stylesheet_hash.map(|function| {
        move |input: CssHashInput<'_>, sets| compiler::hash(&function, input, sets)
    });
    let ask = ask.as_ref().map::<&AskHash<'_>, _>(|ask| ask);
    Ok(outcome(&source, &options, ask))
}

/// Compiles a `.svelte.js` module.
///
/// # Errors
/// An option value this compiler does not take.
#[napi]
pub fn compile_module(
    source: String,
    filename: Option<String>,
    root_dir: Option<String>,
    generate: Option<String>,
    dev: Option<bool>,
    experimental_async: Option<bool>,
) -> napi::Result<Vec<String>> {
    compiler::compile_module(
        &source,
        filename,
        root_dir,
        generate.as_deref(),
        dev.unwrap_or(false),
        experimental_async.unwrap_or(false),
    )
    .map_err(napi::Error::from_reason)
}

/// Parses a component into its modern AST, with the loose parser for an editor when `loose`, for
/// a reader that holds the keys of the first `known` object indexes of `epoch`.
#[napi]
#[must_use]
pub fn parse(source: String, loose: bool, epoch: u32, known: u32) -> compiler::Parsed {
    compiler::parse(&source, loose, epoch, known)
}

/// Formats `source` as the file `file_name`, as oxfmt's `format()` does with Svelte's formatter;
/// `options` is oxfmt's configuration as JSON text.
#[napi]
#[must_use]
pub fn format(file_name: String, source: String, options: String) -> format::Formatted {
    format::format(&file_name, source, &options)
}

/// Lints `source` as the file `file_name` with `configuration`, the text of an `.oxlintrc.json`.
///
/// It runs off the JavaScript thread and resolves to the diagnostics `rsvelte lint --format json`
/// prints, as JSON text. It rejects a configuration that does not parse, names a rule or option the
/// linter does not know, or names a JS plugin that does not load.
#[napi(ts_return_type = "Promise<string>")]
#[must_use]
pub fn lint(file_name: String, source: String, configuration: String) -> AsyncTask<lint::Lint> {
    AsyncTask::new(lint::Lint {
        file_name,
        source,
        configuration,
    })
}

/// Checks the project in `directory` with `source` in place of the file `file_name`.
///
/// It runs off the JavaScript thread and resolves to that file's findings as JSON text. The
/// content mapper is in the directory `programs`.
#[napi(ts_return_type = "Promise<string>")]
#[must_use]
pub fn check(
    directory: String,
    file_name: String,
    source: String,
    programs: String,
) -> AsyncTask<check::Check> {
    rsvelte_command_line::install_programs(programs.into());
    AsyncTask::new(check::Check {
        directory: directory.into(),
        file_name,
        source,
    })
}

/// Runs the `rsvelte` command with `arguments`, its other programs in the directory `programs`,
/// and returns its exit status.
#[napi]
#[must_use]
pub fn run(arguments: Vec<String>, programs: String) -> u32 {
    command::run(&arguments, programs.into())
}
