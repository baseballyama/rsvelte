use std::sync::Arc;

use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::{Registry, ReplacedFile, ReplacedFiles};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_typescript_projection::{Unprojected, unprojected};
use rsvelte_typescript_check::{
    Check, Documents, LanguageDiagnostics, MappedLanguage, MappedLanguages, TypeCheckers,
    TypeScriptDocument, TypeScriptStandIn, TypeScriptView,
};

use crate::Configuration;

/// The identifier of the task that type checks every component.
pub const TASK: &str = "svelte.check/default";

static PLUGIN: Plugin = Plugin {
    identifier: "svelte.check",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[
        Dependency {
            identifier: "svelte.typescript_projection",
            requirement: concat!("=", env!("CARGO_PKG_VERSION")),
        },
        Dependency {
            identifier: "typescript.check",
            requirement: concat!("=", env!("CARGO_PKG_VERSION")),
        },
    ],
};

pub fn register(reg: &mut Registry, config: &Configuration) {
    reg.plugin(&PLUGIN);
    rsvelte_typescript_check::register_service(reg);
    rsvelte_svelte_typescript_projection::register_artifacts(reg);
    rsvelte_svelte_compile::register_validation(reg);
    reg.artifact::<crate::compiler::Compiled>();
    reg.finish_task(Check {
        identifier: TASK,
        documents: Documents::Matching(rsvelte_svelte_syntax::matches),
        tsc: config.check.as_ref().map(|c| c.tsc.clone()),
        stand_in: Some(rsvelte_svelte_typescript_projection::STAND_IN),
        imported: Some(rsvelte_typescript_tree::matches),
        // The TypeScript findings alone, as svelte-check's `--diagnostic-sources js` reports.
        languages: false,
    });
    let env = config
        .check
        .as_ref()
        .map(|c| typescript_env(&c.svelte, &c.content_mapper).map(Arc::new));
    if let Some(check) = &config.check {
        reg.contribute::<MappedLanguages>(MappedLanguage {
            extension: ".svelte",
            content_mapper: check.content_mapper.clone(),
            env: env.as_ref().and_then(|env| env.as_ref().ok()).cloned(),
        });
        reg.contribute::<TypeCheckers>(check.tsc.checker.clone());
    }
    for (path, text) in (env.iter().flatten()).flat_map(|env| &env.replaced) {
        reg.contribute::<ReplacedFiles>(ReplacedFile {
            tasks: &[TASK, rsvelte_typescript_check::TASK],
            path: path.clone(),
            text: text.clone(),
        });
    }
    reg.provide::<TypeScriptView>("svelte", rsvelte_svelte_syntax::matches, move |context| {
        typescript_view(context, env.as_ref())
    });
    reg.provide::<LanguageDiagnostics>("svelte", rsvelte_svelte_syntax::matches, |context| {
        let mut found = context.get::<crate::compiler::Compiled>().clone();
        found.extend(stylesheet_lint(context));
        found
    });
    reg.provide::<TypeScriptStandIn>("svelte", rsvelte_svelte_syntax::matches, |context| {
        let rejected = matches!(
            context.facet::<TypeScriptView>(),
            Some(Ok(TypeScriptDocument::Rejected { .. }))
        );
        let why = match rsvelte_svelte_typescript_projection::read(context) {
            Ok(read) if !rejected => Unprojected::Unsupported(read.component),
            _ => Unprojected::Thrown,
        };
        Some(unprojected(&context.document.text, why))
    });
}

mod environment;
use environment::typescript_env;
mod view;
use view::typescript_view;

#[cfg(test)]
mod tests;

/// What svelte-check's CSS part reports in a style sheet it reads as CSS.
fn stylesheet_lint(context: &DocumentContext<'_>) -> Vec<Diagnostic> {
    let text = context.source_text();
    let Ok(component) = context.get::<rsvelte_svelte_syntax::Parsed>() else {
        return Vec::new();
    };
    match rsvelte_svelte_editor::stylesheet::of(component, text) {
        Ok(Some(sheet)) => rsvelte_svelte_editor::stylesheet::lint::lint(sheet, text),
        _ => Vec::new(),
    }
}
