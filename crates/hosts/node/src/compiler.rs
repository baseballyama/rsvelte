//! `compile`, `compileModule` and `parse` over JavaScript's values. A compile error is data in what
//! they return, so that JavaScript throws it as the official `CompileError`.

use napi::bindgen_prelude::Uint32Array;
use napi_derive::napi;
use rsvelte_svelte_compile::{
    CompileOptions, Development, ModuleCompileOptions, Tables, Target, UNKNOWN_FILENAME, outcome,
    report,
};

/// # Errors
/// An option value this compiler does not take.
pub fn compile(
    source: &str,
    filename: Option<String>,
    generate: Option<&str>,
    development: Development,
    preserve_whitespace: bool,
    stylesheet: Option<&str>,
) -> Result<Vec<String>, String> {
    let options = CompileOptions {
        generate: target(generate)?,
        development,
        filename: named(filename),
        preserve_whitespace,
        inject_stylesheet: rsvelte_svelte_compile::injects_stylesheet(stylesheet)?,
        css_hash: None,
    };
    Ok(outcome(
        source,
        rsvelte_svelte_compile::compile(source, &options),
    ))
}

/// # Errors
/// An option value this compiler does not take.
pub fn compile_module(
    source: &str,
    filename: Option<String>,
    generate: Option<&str>,
    dev: bool,
) -> Result<Vec<String>, String> {
    let options = ModuleCompileOptions {
        generate: target(generate)?,
        dev,
        filename: named(filename),
    };
    Ok(outcome(
        source,
        rsvelte_svelte_compile::compile_module(source, &options),
    ))
}

fn named(filename: Option<String>) -> String {
    filename.unwrap_or_else(|| UNKNOWN_FILENAME.to_owned())
}

fn target(generate: Option<&str>) -> Result<Target, String> {
    match generate {
        None | Some("client") => Ok(Target::Client),
        Some("server") => Ok(Target::Server),
        Some(other) => Err(format!(
            "`generate` is \"client\" or \"server\", not {other:?}"
        )),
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
    pub epoch: Option<u32>,
    pub first: Option<u32>,
    pub keys: Option<String>,
    /// The report, as JSON.
    pub error: Option<String>,
}

#[must_use]
pub fn parse(source: &str, loose: bool, epoch: u32, known: u32) -> Parsed {
    match rsvelte_svelte_compile::parse(source, loose) {
        Ok(syntax_tree) => {
            let Tables {
                tokens,
                literals,
                kinds,
                epoch,
                first,
                keys,
            } = syntax_tree.transfer.into_tables(epoch, known);
            Parsed {
                tokens: Some(Uint32Array::new(tokens)),
                literals: Some(literals),
                kinds: Some(kinds),
                epoch: Some(epoch),
                first: Some(first),
                keys: Some(keys),
                error: None,
            }
        }
        Err(error) => Parsed {
            tokens: None,
            literals: None,
            kinds: None,
            epoch: None,
            first: None,
            keys: None,
            error: Some(report(source, &error)),
        },
    }
}
