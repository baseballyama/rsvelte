use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::plugins::{Dependency, Plugin};
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::performance::measurement;
use rsvelte_kernel::source::document::Document;

/// `check` on the Svelte plugin's artifacts, shared by both targets.
#[derive(Debug)]
pub(crate) struct Checked;

impl Artifact for Checked {
    type Output = R<CheckedComponent>;

    const NAME: &'static str = "vuelte.check";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let c = rsvelte_svelte_syntax::fully_parsed(context).map_err(Clone::clone)?;
        // The translation reads a component svelte accepts, so it fails where svelte does.
        let errors = rsvelte_svelte_compile::compile_errors(
            context,
            true,
            rsvelte_svelte_compile::Erasure::Svelte,
        );
        if let Some(error) = errors
            .raised
            .into_iter()
            .map(|(_, e)| e)
            .next()
            .or(errors.after_analysis)
        {
            return Err(error);
        }
        let compiler_syntax_tree = context
            .get::<rsvelte_svelte_semantic::Lowered>()
            .as_ref()
            .expect("a parsed component is lowered to HIR");
        let resolution = context
            .get::<rsvelte_svelte_semantic::Resolved>()
            .as_ref()
            .expect("a parsed component is resolved");
        let _p = measurement::phase("vuelte.check");
        check(c, compiler_syntax_tree, resolution, context.source_text())
    }
}

pub(crate) static PLUGIN: Plugin = Plugin {
    identifier: "vuelte",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[Dependency {
        identifier: "svelte.semantic",
        requirement: concat!("=", env!("CARGO_PKG_VERSION")),
    }],
};

/// Registers vuelte's tasks on `.svelte` documents, and the Svelte plugin's artifacts they read
/// (which [`rsvelte_svelte_compile::register_validation`] registers too; a second registration is a
/// no-op).
pub fn register(reg: &mut Registry) {
    reg.plugin(&PLUGIN);
    rsvelte_svelte_compile::register_validation(reg);
    reg.artifact::<Checked>()
        .task(Compile { server: false })
        .task(Compile { server: true });
}

/// The module the behavioural oracle mounts with `createVaporApp` (client) or renders with
/// `renderToString(createSSRApp(…))` (server).
#[derive(Debug)]
pub(crate) struct Compile {
    server: bool,
}

impl Compile {
    fn module(&self, context: &DocumentContext<'_>) -> R<(String, Option<String>)> {
        let checked = context.get::<Checked>().as_ref().map_err(Clone::clone)?;
        let c = rsvelte_svelte_syntax::fully_parsed(context).map_err(Clone::clone)?;
        // The translation reads a component svelte accepts, so it fails where svelte does.
        let errors = rsvelte_svelte_compile::compile_errors(
            context,
            true,
            rsvelte_svelte_compile::Erasure::Svelte,
        );
        if let Some(error) = errors
            .raised
            .into_iter()
            .map(|(_, e)| e)
            .next()
            .or(errors.after_analysis)
        {
            return Err(error);
        }
        let compiler_syntax_tree = context
            .get::<rsvelte_svelte_semantic::Lowered>()
            .as_ref()
            .expect("a parsed component is lowered to HIR");
        let resolution = context
            .get::<rsvelte_svelte_semantic::Resolved>()
            .as_ref()
            .expect("a parsed component is resolved");
        let analysis = context
            .get::<rsvelte_svelte_semantic::Analyzed>()
            .as_ref()
            .expect("a parsed component is analysed");
        let t = {
            let _p = measurement::phase("vuelte.translate");
            translate(Input {
                component: c,
                compiler_syntax_tree,
                resolution,
                analysis,
                checked,
                source_text: context.source_text(),
                server: self.server,
                filename: &context.document.path,
            })?
        };
        let _p = measurement::phase("vuelte.vapor");
        let javascript = compile(&t);
        let external_stylesheet = t.css_mode == crate::compilation::template::CssMode::External
            && t.template.custom_element.is_none();
        Ok((
            javascript,
            external_stylesheet.then_some(t.stylesheet).flatten(),
        ))
    }
}

impl Task for Compile {
    fn identifier(&self) -> &'static str {
        if self.server {
            "vuelte.compile/server"
        } else {
            "vuelte.compile/client"
        }
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        match self.module(context) {
            Ok((javascript, stylesheet)) => {
                out.file("js", javascript);
                if let Some(stylesheet) = stylesheet {
                    out.file("css", stylesheet);
                }
            }
            Err(d) => out.diagnostics.push(d),
        }
    }
}

#[cfg(test)]
mod tests;

use crate::compilation::{CheckedComponent, Input, R, check, compile, translate};
