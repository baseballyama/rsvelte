//! The entry points of the official `svelte/compiler`: [`compile`], [`compile_module`] and
//! [`VERSION`], with the option and result names the official package uses. They run the same
//! artifacts as the `svelte.compile` task, on one source.

use std::sync::{Arc, OnceLock};

pub(crate) use filename::Filename;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::performance::stack::for_text;
use rsvelte_kernel::source::document::{Document, DocumentError};
use rsvelte_kernel::source::positions::{LineBreaks, Span};
use rsvelte_plugin_interface::Function;

use crate::computation::CompileConfiguration;
use crate::rejection::Rejection;
use crate::{Configuration, CssHash, Development, Target};

/// The version of the official compiler whose output this compiler reproduces.
pub const VERSION: &str = "5.63.0";

/// The filename of a source the caller did not name.
pub const UNKNOWN_FILENAME: &str = "(unknown)";

/// The official `CompileOptions` that this compiler reads. Components are always in runes mode.
#[derive(Clone, Debug)]
pub struct CompileOptions {
    /// The component's name derives from it, and its CSS hash from it below `root_dir`.
    pub filename: String,
    /// The official `rootDir`: the hashes, `$.FILENAME` and the diagnostics name the file below
    /// it.
    pub root_dir: Option<String>,
    pub generate: Target,
    pub development: Development,
    pub preserve_whitespace: bool,
    /// The `css: 'injected'` option.
    pub inject_stylesheet: bool,
    pub css_hash: Option<Function<CssHash>>,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            filename: UNKNOWN_FILENAME.to_owned(),
            root_dir: None,
            generate: Target::Client,
            development: Development::default(),
            preserve_whitespace: false,
            inject_stylesheet: false,
            css_hash: None,
        }
    }
}

/// Whether the official `css` option, `"external"` (the default) or `"injected"`, injects the
/// stylesheet.
///
/// # Errors
///
/// Any other value.
pub fn injects_stylesheet(stylesheet: Option<&str>) -> Result<bool, String> {
    match stylesheet {
        None | Some("external") => Ok(false),
        Some("injected") => Ok(true),
        Some(other) => Err(format!(
            "`css` is \"external\" or \"injected\", not {other:?}"
        )),
    }
}

/// The official `ModuleCompileOptions`.
#[derive(Clone, Debug)]
pub struct ModuleCompileOptions {
    pub filename: String,
    pub root_dir: Option<String>,
    pub generate: Target,
    pub dev: bool,
}

impl Default for ModuleCompileOptions {
    fn default() -> Self {
        Self {
            filename: UNKNOWN_FILENAME.to_owned(),
            root_dir: None,
            generate: Target::Client,
            dev: false,
        }
    }
}

#[derive(Debug)]
pub struct CompileResult {
    pub js: JavaScript,
    /// The scoped stylesheet, when the component has one and does not inject it.
    pub css: Option<Stylesheet>,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug)]
pub struct JavaScript {
    pub code: String,
    /// A source map (version 3) from `code` to the source.
    pub map: String,
}

#[derive(Debug)]
pub struct Stylesheet {
    pub code: String,
    /// A source map (version 3) from `code` to the source.
    pub map: String,
}

/// Compiles a component, as the official `compile(source, options)` does.
///
/// # Errors
///
/// The first [`Diagnostic`]: what the official compiler rejects, or what this port does not
/// handle yet.
pub fn compile(source: &str, options: &CompileOptions) -> Result<CompileResult, Diagnostic> {
    (compile_reported(source, options))
        .map(|reported| reported.result)
        .map_err(|rejection| rejection.diagnostic)
}

/// A compile, with what a JavaScript host needs to report it as the official compiler does.
pub(crate) struct Reported {
    pub(crate) result: CompileResult,
    /// How many of the warnings, from the first, the official compiler emits before its analysis.
    pub(crate) warnings_before_analysis: usize,
    /// The options that `<svelte:options>` sets, which the official compiler takes over the
    /// caller's.
    pub(crate) component_sets: ComponentSets,
}

/// Whether a component's `<svelte:options>` sets the stylesheet option (`css`) and `runes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ComponentSets {
    pub(crate) stylesheet: bool,
    pub(crate) runes: bool,
}

pub(crate) fn compile_reported(
    source: &str,
    options: &CompileOptions,
) -> Result<Reported, Rejection> {
    for_text(source.len(), || compile_component(source, options))
}

fn compile_component(source: &str, options: &CompileOptions) -> Result<Reported, Rejection> {
    let (preserve_whitespace, inject_stylesheet) =
        (options.preserve_whitespace, options.inject_stylesheet);
    let own = (options.css_hash.clone()).map(|stylesheet_hash| {
        registry(
            Some(stylesheet_hash),
            preserve_whitespace,
            inject_stylesheet,
        )
    });
    let registry = own
        .as_ref()
        .unwrap_or_else(|| shared_registry(preserve_whitespace, inject_stylesheet));
    let filename = Filename::new(&options.filename, options.root_dir.as_deref());
    let document = document(filename, source).map_err(Rejection::parsing)?;
    let context = DocumentContext::new(&document, registry.artifacts());
    let compiled = crate::task::compiled(&context, options.generate, options.development, true)?;
    let map = compiled.javascript.source_map(
        context.source_text(),
        context.lines(LineBreaks::Newline),
        source_name(&options.filename),
    );
    // Rendered again with its map, which only this entry point returns.
    let stylesheet = compiled.stylesheet.and_then(|_| {
        let (code, map) = crate::computation::mapped_stylesheet(&context, options.development.dev)?;
        Some(Stylesheet { code, map })
    });
    let component_sets = (context.get::<rsvelte_svelte_syntax::Parsed>().as_ref().ok())
        .map_or_else(ComponentSets::default, |component| ComponentSets {
            stylesheet: component.svelte_option(source, "css").is_some(),
            runes: component.svelte_option(source, "runes").is_some(),
        });
    Ok(Reported {
        result: CompileResult {
            js: JavaScript {
                code: compiled.javascript.out,
                map,
            },
            css: stylesheet,
            warnings: compiled.warnings.to_vec(),
        },
        warnings_before_analysis: compiled.warnings_before_analysis,
        component_sets,
    })
}

/// The registry that every [`compile`] with these options and the default CSS hash reads: to build
/// one takes a fifth of a one-element component's compile.
fn shared_registry(preserve_whitespace: bool, inject_stylesheet: bool) -> &'static Registry {
    static REGISTRIES: [[OnceLock<Registry>; 2]; 2] = [const { [const { OnceLock::new() }; 2] }; 2];
    REGISTRIES[usize::from(preserve_whitespace)][usize::from(inject_stylesheet)]
        .get_or_init(|| registry(None, preserve_whitespace, inject_stylesheet))
}

fn registry(
    stylesheet_hash: Option<Function<CssHash>>,
    preserve_whitespace: bool,
    inject_stylesheet: bool,
) -> Registry {
    let mut registry = Registry::new();
    crate::register(&mut registry);
    let configuration = Arc::new(Configuration {
        css_hash: stylesheet_hash,
        preserve_whitespace,
        stylesheet: if inject_stylesheet {
            crate::StylesheetPlacement::Injected
        } else {
            crate::StylesheetPlacement::External
        },
    });
    // Every document of this registry is a component, whatever its filename says.
    registry.provide::<CompileConfiguration>(
        "svelte",
        |_| true,
        move |_| Arc::clone(&configuration),
    );
    registry
}

/// Compiles a `.svelte.js` module, as the official `compileModule(source, options)` does. Like the
/// official one, it reads JavaScript only: strip the types of a `.svelte.ts` module first.
///
/// # Errors
///
/// The first [`Diagnostic`]: what the official compiler rejects, or what this port does not
/// handle yet.
pub fn compile_module(
    source: &str,
    options: &ModuleCompileOptions,
) -> Result<CompileResult, Diagnostic> {
    (compile_module_reported(source, options))
        .map(|reported| reported.result)
        .map_err(|rejection| rejection.diagnostic)
}

pub(crate) fn compile_module_reported(
    source: &str,
    options: &ModuleCompileOptions,
) -> Result<Reported, Rejection> {
    for_text(source.len(), || compile_javascript(source, options))
}

fn compile_javascript(source: &str, options: &ModuleCompileOptions) -> Result<Reported, Rejection> {
    let filename = Filename::new(&options.filename, options.root_dir.as_deref());
    let document = document(filename, source).map_err(Rejection::parsing)?;
    let lines = rsvelte_kernel::source::positions::LineIndex::new(source);
    // The official one reads JavaScript whatever the name says.
    let read =
        crate::module::read(&document, oxc_span::SourceType::mjs()).map_err(Rejection::parsing)?;
    let module = crate::module::compiled(
        &read,
        &document,
        options.generate,
        options.dev,
        Some(&lines),
    )?;
    let map = module
        .javascript
        .source_map(source, &lines, source_name(&options.filename));
    Ok(Reported {
        result: CompileResult {
            js: JavaScript {
                code: module.javascript.out,
                map,
            },
            css: None,
            warnings: module.warnings,
        },
        warnings_before_analysis: read.warnings_before_analysis,
        component_sets: ComponentSets::default(),
    })
}

/// The official map names the source by its file name alone, so that a preprocessor's map, which
/// names it so, joins it.
pub(crate) fn source_name(filename: &str) -> &str {
    filename
        .rfind(['/', '\\'])
        .map_or(filename, |at| &filename[at + 1..])
}

/// The document named as the output names it, read from the file as the caller wrote it, which
/// the component's name comes from.
fn document(filename: Filename<'_>, source: &str) -> Result<Document, Diagnostic> {
    let relative = filename.relative();
    let named = relative != filename.written;
    let document = Document::new(relative.into_owned(), source.to_owned()).map_err(
        |DocumentError::TooLarge(n)| {
            Diagnostic::error(
                "svelte.compile.too_large",
                format!("the source is {n} bytes, too long for 32-bit positions"),
                Span::new(0, 0),
            )
        },
    )?;
    Ok(if named {
        document.given_as(filename.written.to_owned())
    } else {
        document
    })
}

mod filename;
#[cfg(test)]
mod tests;
