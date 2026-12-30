//! `compile`, `compileModule` and `parse` of `@rsvelte/rsvelte/compiler` in a browser.
//!
//! Each takes and returns what the Node.js addon's function does, so that one JavaScript module
//! shapes both into the official results.
// On a function, the expectation goes unfulfilled on the code wasm-bindgen generates from it.
#![expect(
    clippy::needless_pass_by_value,
    reason = "a JavaScript string arrives owned"
)]

use rsvelte_plugin_interface::{CallError, Function};
use rsvelte_svelte_compile::{
    CompileOptions, CssHash, CssHashInput, Development, ModuleCompileOptions, Target,
    module_outcome, outcome, report,
};
use send_wrapper::SendWrapper;
use wasm_bindgen::prelude::*;

/// The version of the official compiler whose output this compiler reproduces.
#[wasm_bindgen]
#[must_use]
pub fn version() -> String {
    rsvelte_svelte_compile::VERSION.to_owned()
}

/// Compiles a component into the strings of `rsvelte_svelte_compile::outcome`.
///
/// # Errors
/// A `generate` this compiler does not take.
#[wasm_bindgen]
#[expect(
    clippy::too_many_arguments,
    reason = "each property of an options object costs a call into the JavaScript engine"
)]
pub fn compile(
    source: &str,
    filename: Option<String>,
    root_dir: Option<String>,
    generate: Option<String>,
    dev: Option<bool>,
    hmr: Option<bool>,
    preserve_whitespace: Option<bool>,
    stylesheet: Option<String>,
    custom_element: Option<bool>,
    stylesheet_hash: Option<js_sys::Function>,
) -> Result<Vec<String>, JsError> {
    let options = CompileOptions {
        generate: target(generate.as_deref())?,
        development: Development {
            dev: dev.unwrap_or(false),
            hmr: hmr.unwrap_or(false),
        },
        filename: filename.unwrap_or_else(|| CompileOptions::default().filename),
        root_dir,
        preserve_whitespace: preserve_whitespace.unwrap_or(false),
        inject_stylesheet: rsvelte_svelte_compile::injects_stylesheet(stylesheet.as_deref())
            .map_err(|error| JsError::new(&error))?,
        css_hash: stylesheet_hash.map(hashing),
        custom_element: custom_element.unwrap_or(false),
    };
    Ok(outcome(source, &options))
}

/// The caller's hash function, which only the thread that owns its JavaScript engine can call.
fn hashing(function: js_sys::Function) -> Function<CssHash> {
    let function = SendWrapper::new(function);
    Function::<CssHash>::new(
        move |CssHashInput {
                  name,
                  filename,
                  css,
              }| {
            function
                .call3(
                    &JsValue::UNDEFINED,
                    &name.into(),
                    &filename.into(),
                    &css.into(),
                )
                .ok()
                .and_then(|hash| hash.as_string())
                .ok_or_else(|| CallError("`cssHash` returned no string".to_owned()))
        },
    )
}

/// Compiles a `.svelte.js` module.
///
/// # Errors
/// A `generate` this compiler does not take.
#[wasm_bindgen(js_name = compileModule)]
pub fn compile_module(
    source: &str,
    filename: Option<String>,
    root_dir: Option<String>,
    generate: Option<String>,
    dev: Option<bool>,
) -> Result<Vec<String>, JsError> {
    let options = ModuleCompileOptions {
        generate: target(generate.as_deref())?,
        dev: dev.unwrap_or(false),
        filename: filename.unwrap_or_else(|| ModuleCompileOptions::default().filename),
        root_dir,
    };
    Ok(module_outcome(source, &options))
}

/// A component's modern AST as its transfer (see `rsvelte_svelte_compile::Transfer`), or why it
/// does not parse.
#[wasm_bindgen(getter_with_clone)]
#[derive(Debug)]
pub struct Parsed {
    pub tokens: Option<Vec<u32>>,
    pub literals: Option<String>,
    pub kinds: Option<String>,
    pub epoch: Option<u32>,
    pub first: Option<u32>,
    pub keys: Option<String>,
    /// The report, as JSON.
    pub error: Option<String>,
}

/// Parses a component, with the loose parser for an editor when `loose`, for a reader that holds
/// the keys of the first `known` object indexes of `epoch`.
///
/// The source comes as its UTF-8 bytes, which JavaScript's `TextEncoder` writes faster than the
/// binding copies a string.
///
/// # Errors
///
/// `source` is not UTF-8.
#[wasm_bindgen]
pub fn parse(source: &[u8], loose: bool, epoch: u32, known: u32) -> Result<Parsed, String> {
    let source = std::str::from_utf8(source).map_err(|error| error.to_string())?;
    Ok(match rsvelte_svelte_compile::parse(source, loose) {
        Ok(syntax_tree) => {
            let rsvelte_svelte_compile::Tables {
                tokens,
                literals,
                kinds,
                epoch,
                first,
                keys,
            } = syntax_tree.transfer.into_tables(epoch, known);
            Parsed {
                tokens: Some(tokens),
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
    })
}

fn target(generate: Option<&str>) -> Result<Target, JsError> {
    match generate {
        None | Some("client") => Ok(Target::Client),
        Some("server") => Ok(Target::Server),
        Some(other) => Err(JsError::new(&format!(
            "`generate` is \"client\" or \"server\", not {other:?}"
        ))),
    }
}

#[cfg(test)]
mod tests;
