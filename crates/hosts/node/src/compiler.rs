//! `compile`, `compileModule` and `parse` over JavaScript's values. A compile error is data in what
//! they return, so that JavaScript throws it as the official `CompileError`.

use napi::Env;
use napi::bindgen_prelude::{FnArgs, Function as JavaScriptFunction, Uint32Array};
use napi_derive::napi;
use rsvelte_plugin_interface::{CallError, Function};
use rsvelte_svelte_compile::{
    CssHash, ModuleCompileOptions, Tables, Target, UNKNOWN_FILENAME, module_outcome, report,
};
use send_wrapper::SendWrapper;

/// JavaScript's `cssHash`, called with the name, the filename and the stylesheet.
pub type Hash<'a> = JavaScriptFunction<'a, FnArgs<(String, String, String)>, String>;

/// The caller's hash function, which only the thread that owns its JavaScript engine can call.
///
/// # Errors
/// The engine gives no reference to the function.
pub fn hashing(env: Env, function: &Hash<'_>) -> napi::Result<Function<CssHash>> {
    let held = SendWrapper::new((env, function.create_ref()?));
    Ok(Function::<CssHash>::new(move |input| {
        let (env, function) = &*held;
        function
            .borrow_back(env)
            .and_then(|function| {
                let given = (
                    input.name.to_owned(),
                    input.filename.to_owned(),
                    input.css.to_owned(),
                );
                function.call(given.into())
            })
            .map_err(|error| CallError(error.to_string()))
    }))
}

/// # Errors
/// An option value this compiler does not take.
pub fn compile_module(
    source: &str,
    filename: Option<String>,
    root_dir: Option<String>,
    generate: Option<&str>,
    dev: bool,
) -> Result<Vec<String>, String> {
    let options = ModuleCompileOptions {
        generate: target(generate)?,
        dev,
        filename: named(filename),
        root_dir,
    };
    Ok(module_outcome(source, &options))
}

#[must_use]
pub fn named(filename: Option<String>) -> String {
    filename.unwrap_or_else(|| UNKNOWN_FILENAME.to_owned())
}

/// # Errors
/// Another target than svelte's two.
pub fn target(generate: Option<&str>) -> Result<Target, String> {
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
