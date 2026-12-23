//! The options and results of `compile` and `compileModule`, as JavaScript objects. A compile
//! error is data in the outcome, so that JavaScript throws it as the official `CompileError`.

use napi::bindgen_prelude::Uint32Array;
use napi_derive::napi;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::positions::{LineColumn, LineIndex};
use rsvelte_svelte_compile::{
    CompileOptions, CompileResult, Development, ModuleCompileOptions, Target, Transfer,
};

/// The official options this compiler takes; `rsvelte/compiler` refuses the others by name.
#[napi(object)]
#[derive(Debug)]
pub struct Options {
    pub filename: Option<String>,
    pub generate: Option<String>,
    pub dev: Option<bool>,
    /// Read by `compile` alone, as the official `compileModule` reads no `hmr`.
    pub hmr: Option<bool>,
    pub preserve_whitespace: Option<bool>,
    /// `"external"` or `"injected"`; read by `compile` alone.
    #[napi(js_name = "css")]
    pub stylesheet: Option<String>,
}

#[napi(object)]
#[derive(Debug, PartialEq, Eq)]
pub struct Position {
    /// From 1.
    pub line: u32,
    /// In UTF-16 code units, from 0.
    pub column: u32,
    /// The UTF-16 offset in the source.
    pub character: u32,
}

/// A warning or the error, with the official `code`.
#[napi(object)]
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub code: String,
    pub message: String,
    pub start: Position,
    pub end: Position,
}

#[napi(object)]
#[derive(Debug)]
pub struct Output {
    pub code: String,
    /// A source map (version 3) as JSON.
    pub map: Option<String>,
}

#[napi(object)]
#[derive(Debug)]
pub struct Compiled {
    #[napi(js_name = "js")]
    pub javascript: Output,
    #[napi(js_name = "css")]
    pub stylesheet: Option<Output>,
    pub warnings: Vec<Report>,
}

/// Exactly one of the two.
#[napi(object)]
#[derive(Debug)]
pub struct Outcome {
    pub compiled: Option<Compiled>,
    pub error: Option<Report>,
}

/// # Errors
/// An option value this compiler does not take.
pub fn compile(source: &str, options: Options) -> Result<Outcome, String> {
    let options = CompileOptions {
        generate: target(&options)?,
        development: Development {
            dev: options.dev.unwrap_or(false),
            hmr: options.hmr.unwrap_or(false),
        },
        filename: filename(options.filename),
        preserve_whitespace: options.preserve_whitespace.unwrap_or(false),
        inject_stylesheet: rsvelte_svelte_compile::injects_stylesheet(
            options.stylesheet.as_deref(),
        )?,
        css_hash: None,
    };
    Ok(outcome(
        source,
        rsvelte_svelte_compile::compile(source, &options),
    ))
}

/// # Errors
/// An option value this compiler does not take.
pub fn compile_module(source: &str, options: Options) -> Result<Outcome, String> {
    let options = ModuleCompileOptions {
        generate: target(&options)?,
        dev: options.dev.unwrap_or(false),
        filename: filename(options.filename),
    };
    Ok(outcome(
        source,
        rsvelte_svelte_compile::compile_module(source, &options),
    ))
}

fn filename(filename: Option<String>) -> String {
    filename.unwrap_or_else(|| ModuleCompileOptions::default().filename)
}

fn target(options: &Options) -> Result<Target, String> {
    match options.generate.as_deref() {
        None | Some("client") => Ok(Target::Client),
        Some("server") => Ok(Target::Server),
        Some(other) => Err(format!(
            "`generate` is \"client\" or \"server\", not {other:?}"
        )),
    }
}

fn outcome(source: &str, result: Result<CompileResult, Diagnostic>) -> Outcome {
    let lines = LineIndex::new(source);
    match result {
        Ok(result) => Outcome {
            compiled: Some(Compiled {
                javascript: Output {
                    code: result.js.code,
                    map: Some(result.js.map),
                },
                stylesheet: result.css.map(|stylesheet| Output {
                    code: stylesheet.code,
                    map: Some(stylesheet.map),
                }),
                warnings: result
                    .warnings
                    .iter()
                    .map(|warning| report(&lines, warning))
                    .collect(),
            }),
            error: None,
        },
        Err(error) => Outcome {
            compiled: None,
            error: Some(report(&lines, &error)),
        },
    }
}

fn report(lines: &LineIndex, diagnostic: &Diagnostic) -> Report {
    Report {
        code: diagnostic.code.to_string(),
        message: diagnostic.message.clone(),
        start: position(&lines.line_column(diagnostic.span.start_offset)),
        end: position(&lines.line_column(diagnostic.span.end_offset)),
    }
}

const fn position(at: &LineColumn) -> Position {
    Position {
        line: at.line,
        column: at.column,
        character: at.character,
    }
}

/// The modern AST as its transfer (see `rsvelte_svelte_compile::Transfer`), or the parse error.
#[napi(object)]
#[expect(
    missing_debug_implementations,
    reason = "napi's typed array has no Debug"
)]
pub struct Parsed {
    pub tokens: Option<Uint32Array>,
    pub literals: Option<String>,
    pub kinds: Option<String>,
    pub keys: Option<String>,
    /// A literal holds a bigint or a regular expression, which the reader revives.
    #[napi(js_name = "revive")]
    pub needs_revival: bool,
    pub error: Option<Report>,
}

#[must_use]
pub fn parse(source: &str, loose: bool) -> Parsed {
    match rsvelte_svelte_compile::parse(source, loose) {
        Ok(syntax_tree) => {
            let Transfer {
                tokens,
                literals,
                kinds,
                keys,
                ..
            } = syntax_tree.transfer;
            Parsed {
                tokens: Some(Uint32Array::new(tokens)),
                literals: Some(literals),
                kinds: Some(kinds),
                keys: Some(keys),
                needs_revival: syntax_tree.needs_revival,
                error: None,
            }
        }
        Err(error) => Parsed {
            tokens: None,
            literals: None,
            kinds: None,
            keys: None,
            needs_revival: false,
            error: Some(report(&LineIndex::new(source), &error)),
        },
    }
}
