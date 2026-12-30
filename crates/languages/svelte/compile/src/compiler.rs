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
use rsvelte_plugin_interface::{CallError, Function};
use rsvelte_svelte_semantic::component_input;

use crate::computation::Validated;
use crate::identity::hash_input;
use crate::rejection::{Reached, Rejection};
use crate::warnings::Warned;
use crate::{Configuration, CssHash, CssHashInput, Development, Renderer, Target};

/// The version of the official compiler whose output this compiler reproduces.
pub const VERSION: &str = "5.63.0";

/// The filename of a source the caller did not name.
pub const UNKNOWN_FILENAME: &str = "(unknown)";

/// The official `CompileOptions` that this compiler reads. Components are always in runes mode.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an option of svelte's own"
)]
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
    pub custom_element: bool,
    /// The `experimental.async` option: `await` at the top level of a component, in its markup
    /// and in deriveds.
    pub experimental_async: bool,
    /// The `experimental.customRenderer` option, resolved for this component's file.
    pub renderer: Renderer,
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
            custom_element: false,
            experimental_async: false,
            renderer: Renderer::Dom,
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
    /// The `experimental.async` option.
    pub experimental_async: bool,
}

impl Default for ModuleCompileOptions {
    fn default() -> Self {
        Self {
            filename: UNKNOWN_FILENAME.to_owned(),
            root_dir: None,
            generate: Target::Client,
            dev: false,
            experimental_async: false,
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
    (compile_reported(source, options, None))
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

/// Whether a component's `<svelte:options>` sets the stylesheet option (`css`), `runes` and
/// `customRenderer`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ComponentSets {
    pub stylesheet: bool,
    pub runes: bool,
    pub renderer: bool,
}

impl ComponentSets {
    /// The names of the options, separated by spaces.
    #[must_use]
    pub const fn names(self) -> &'static str {
        match (self.stylesheet, self.runes, self.renderer) {
            (false, false, false) => "",
            (true, false, false) => "css",
            (false, true, false) => "runes",
            (true, true, false) => "css runes",
            (false, false, true) => "customRenderer",
            (true, false, true) => "css customRenderer",
            (false, true, true) => "runes customRenderer",
            (true, true, true) => "css runes customRenderer",
        }
    }
}

/// Compiles `source`; `ask`, if given, takes the place of [`CompileOptions::css_hash`].
pub(crate) fn compile_reported(
    source: &str,
    options: &CompileOptions,
    ask: Option<&AskHash<'_>>,
) -> Result<Reported, Rejection> {
    let answer = Arc::new(OnceLock::new());
    let asked = ask.map(|_| {
        let answer = Arc::clone(&answer);
        Function::<CssHash>::new(move |_| answer.get().cloned().expect("asked before it is read"))
    });
    let function = asked.or_else(|| options.css_hash.clone());
    let own =
        (function.is_some() || options.renderer.is_enabled()).then(|| registry(options, function));
    let registry = own.as_ref().unwrap_or_else(|| shared_registry(options));
    let filename = Filename::new(&options.filename, options.root_dir.as_deref());
    let document = document(filename, source).map_err(Rejection::parsing)?;
    // Each `for_text` also drops what it leaves: a tree is dropped as deep as it nests.
    let mut context = DocumentContext::new(&document, registry.artifacts());
    if let Some(ask) = ask {
        context = for_text(source.len(), || analyzed(context))?;
        // Out of `for_text`: a JavaScript engine crashes on a stack that is not its thread's.
        if let Some(input) = component_input(&context)
            && let Some(style) = input.style
        {
            let sets = component_sets(&context);
            answer.get_or_init(|| hash_input(&input, style, |input| ask(input, sets)));
        }
    }
    for_text(source.len(), || {
        let reported = compile_component(&context, options).map_err(|rejection| Rejection {
            component_sets: component_sets(&context),
            ..rejection
        });
        drop(context);
        reported
    })
}

/// What a JavaScript host asks for the hash of a stylesheet, on the thread's own stack, once the
/// official compiler would: with the options `<svelte:options>` sets.
pub type AskHash<'a> = dyn Fn(CssHashInput<'_>, ComponentSets) -> Result<String, CallError> + 'a;

/// # Errors
///
/// An error that the official compiler raises before it asks for the stylesheet's hash.
fn analyzed(context: DocumentContext<'_>) -> Result<DocumentContext<'_>, Rejection> {
    if component_input(&context).is_none() {
        return Ok(context);
    }
    let error = match context.get::<Validated>() {
        Ok(_) => context.get::<Warned>().as_ref().err(),
        Err(error) => Some(error),
    };
    match error {
        Some(error) if error.reached != Reached::Analysis => Err(Rejection {
            component_sets: component_sets(&context),
            ..error.clone()
        }),
        _ => Ok(context),
    }
}

fn component_sets(context: &DocumentContext<'_>) -> ComponentSets {
    let source = context.source_text();
    (context.get::<rsvelte_svelte_syntax::Parsed>().as_ref().ok()).map_or_else(
        ComponentSets::default,
        |component| ComponentSets {
            stylesheet: component.svelte_option(source, "css").is_some(),
            runes: component.svelte_option(source, "runes").is_some(),
            renderer: component.svelte_option(source, "customRenderer").is_some(),
        },
    )
}

fn compile_component(
    context: &DocumentContext<'_>,
    options: &CompileOptions,
) -> Result<Reported, Rejection> {
    let compiled = crate::task::compiled(context, options.generate, options.development, true)?;
    let map = compiled.javascript.source_map(
        context.source_text(),
        context.lines(LineBreaks::Newline),
        source_name(&options.filename),
    );
    // Rendered again with its map, which only this entry point returns.
    let stylesheet = compiled.stylesheet.and_then(|_| {
        let (code, map) = crate::computation::mapped_stylesheet(context, options.development.dev)?;
        Some(Stylesheet { code, map })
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
        component_sets: component_sets(context),
    })
}

/// The registry that every [`compile`] with these options and the default CSS hash reads: to build
/// one takes a fifth of a one-element component's compile.
fn shared_registry(options: &CompileOptions) -> &'static Registry {
    static REGISTRIES: [OnceLock<Registry>; 16] = [const { OnceLock::new() }; 16];
    let index = usize::from(options.preserve_whitespace)
        | (usize::from(options.inject_stylesheet) << 1)
        | (usize::from(options.custom_element) << 2)
        | (usize::from(options.experimental_async) << 3);
    REGISTRIES[index].get_or_init(|| registry(options, None))
}

fn registry(options: &CompileOptions, stylesheet_hash: Option<Function<CssHash>>) -> Registry {
    let mut registry = Registry::new();
    crate::register(&mut registry);
    let configuration = Arc::new(Configuration {
        css_hash: stylesheet_hash,
        custom_element: options.custom_element,
        preserve_whitespace: options.preserve_whitespace,
        stylesheet: if options.inject_stylesheet {
            crate::StylesheetPlacement::Injected
        } else {
            crate::StylesheetPlacement::External
        },
        experimental_async: options.experimental_async,
        renderer: options.renderer.clone(),
    });
    // Every document of this registry is a component, whatever its filename says.
    crate::task::configure(&mut registry, configuration, |_| true);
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
        options.experimental_async,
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
