//! The Svelte compiler's own errors and warnings, which svelte-check reports in a component
//! before TypeScript's findings.

use std::path::Path;

use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::file_facts::{FileFact, FileFacts};
use rsvelte_kernel::diagnostics::{Diagnostic, Severity};
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_compile::Erasure;
use rsvelte_svelte_compile::svelte_config::{self, SvelteConfig, Warning};
use rsvelte_svelte_semantic::warnings::{self, Options};
use rsvelte_svelte_semantic::{Analyzed, Lowered, Resolved};
use rsvelte_svelte_syntax::Parsed;
use rsvelte_svelte_syntax::parse::{Languages, checked_scripts};
use rsvelte_svelte_syntax::syntax_tree::Script;

/// What svelte-check reports of a compile: the error that stops it, else the warnings it shows.
#[derive(Debug)]
pub(crate) struct Compiled;

impl Artifact for Compiled {
    type Output = Vec<Diagnostic>;

    const NAME: &'static str = "svelte.check.compiler";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let source = context.source_text();
        let config = context
            .document
            .file
            .as_deref()
            .map_or_else(SvelteConfig::missing, |file| {
                config_near(context.files(), file)
            });
        // Svelte validates its options before it parses the component.
        let experimental_async = match config.experimental_async.enabled() {
            Ok(enabled) => enabled,
            Err(error) => return vec![error],
        };
        let component = match context.get::<Parsed>() {
            Ok(component) => component,
            Err(error) => return thrown(source, error),
        };
        let Some(resolution) = context.get::<Resolved>().as_ref() else {
            return Vec::new();
        };
        if let Some(error) = rsvelte_svelte_semantic::javascript_error::parse_error(resolution) {
            return thrown(source, &error);
        }
        let Some(compiler_syntax_tree) = context.get::<Lowered>().as_ref() else {
            return Vec::new();
        };
        let analysis = (component.style.is_some())
            .then(|| context.get::<Analyzed>().as_ref())
            .flatten();
        let found = warnings::warnings(
            component,
            compiler_syntax_tree,
            resolution,
            analysis,
            source,
            Some(&context.document.path),
            Options {
                runes: config.runes,
                custom_element: false,
                server: false,
                experimental_async,
            },
        );
        let languages = checked_scripts(source).languages;
        // The preprocessors take a script only by this name of the language.
        let takes = |script: Option<&Script>| {
            script.is_some_and(|script| {
                (script.attributes.iter()).any(|(name, value)| {
                    name.text(source) == "lang" && value.is_some_and(|it| it.text(source) == "ts")
                })
            })
        };
        let erasure = if config.transpiles_typescript {
            Erasure::Preprocessor {
                module: takes(component.module.as_ref()),
                instance: takes(component.instance.as_ref()),
            }
        } else {
            Erasure::Svelte
        };
        // A style sheet that does not parse stops the compile before analysis.
        let first_error = component.style_error().cloned().or_else(|| {
            let others = rsvelte_svelte_compile::compile_errors(context, found.runes, erasure);
            (found.first_error_with(component, experimental_async, &others.raised))
                .or(others.after_analysis)
        });
        if let Some(error) = first_error {
            return thrown(source, &error);
        }
        // `compile` drops what the config's `warningFilter` rejects.
        let kept = |warning: &Diagnostic| {
            config.on_warning.as_ref().is_none_or(|filter| {
                (filter.0)(Warning {
                    code: warning.code.to_string(),
                    message: warning.message.clone(),
                })
                .is_some()
            })
        };
        (found.compiled())
            .filter(|warning| kept(warning) && shows(&languages, &warning.code))
            .map(|warning| Diagnostic {
                severity: Severity::Warning,
                ..warning.clone()
            })
            .collect()
    }
}

/// The configuration nearest above the component, as svelte-check loads it, read without
/// running it, or [`SvelteConfig::missing`], also when it does not parse, as svelte-check falls
/// back.
fn config_near(files: &FileFacts, file: &Path) -> SvelteConfig {
    let file = std::path::absolute(file).unwrap_or_else(|_| file.to_owned());
    (file.ancestors().skip(1))
        .find_map(|directory| (*files.get::<ConfigFile>(directory)).clone())
        .unwrap_or_else(SvelteConfig::missing)
}

/// The configuration of a directory: the Svelte options its `vite.config.*` passes a plugin, else
/// its `svelte.config.*`, in those orders; `None` without either file.
struct ConfigFile;

impl FileFact for ConfigFile {
    type Output = Option<SvelteConfig>;

    const NAME: &'static str = "svelte.check.svelte_config";

    fn read(path: &Path) -> Self::Output {
        svelte_config::in_directory(path, |file| std::fs::read_to_string(file).ok())
            .map(|config| config.unwrap_or_else(|_| SvelteConfig::missing()))
    }
}

/// The error a compile throws, as svelte-check reports it without a Svelte config: hidden when it
/// reads as the syntax of a language a preprocessor would remove, else with its suggestions for a
/// script or a style.
fn thrown(source: &str, error: &Diagnostic) -> Vec<Diagnostic> {
    if !error.message.contains("expected") {
        return vec![error.clone()];
    }
    let languages = checked_scripts(source).languages;
    if languages.script.is_some() || languages.style.is_some() || languages.template.is_some() {
        return Vec::new();
    }
    let at = error.span.start_offset;
    let holds = |content: Option<Span>| {
        content.is_some_and(|content| content.start_offset <= at && at <= content.end_offset)
    };
    let hint = if holds(languages.script_content) {
        SCRIPT_HINT
    } else if holds(languages.style_content) {
        STYLE_HINT
    } else {
        return vec![error.clone()];
    };
    let message = format!(
        "{}\n\nIf you expect this syntax to work, here are some suggestions: {hint}\nDid you \
         setup a `svelte.config.js` or `vite.config.js`? \nSee \
         https://github.com/sveltejs/language-tools/tree/master/docs#using-with-preprocessors for \
         more info.",
        error.message
    );
    vec![Diagnostic {
        message,
        ..error.clone()
    }]
}

const SCRIPT_HINT: &str = "\nIf you use typescript with `svelte-preprocess`, did you add \
                           `lang=\"ts\"` to your `script` tag? ";

const STYLE_HINT: &str = "\nIf you use less/SCSS with `svelte-preprocess`, did you add \
                          `lang=\"scss\"`/`lang=\"less\"` to your `style` tag? If you use \
                          SCSS, it may be necessary to add the path to your NODE runtime to the \
                          setting `svelte.language-server.runtime`, or use `sass` instead of \
                          `node-sass`. ";

/// Whether svelte-check shows the warning `code` without a Svelte config: only accessibility
/// warnings when the template or a script is in a language other than TypeScript, and no unused
/// selector in a style sheet in another language.
fn shows(languages: &Languages<'_>, code: &str) -> bool {
    let other_script = languages.script.is_some_and(|lang| lang != "ts");
    if (languages.template.is_some() || other_script) && !code.starts_with("a11y") {
        return false;
    }
    !(languages.style.is_some() && code == "css_unused_selector")
}
