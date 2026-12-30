//! The components and modules of `corpus/svelte` that name `await`, compiled with
//! `experimental.async` and compared with the official output and the parity ledger.

use std::process::ExitCode;

use rsvelte_corpus::Conformance;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_compile::{Compile, CompileModule, Configuration, Development, Target};
use rsvelte_svelte_semantic::legacy::legacy_syntax;
use rsvelte_svelte_semantic::{Resolved, Warned};
use rsvelte_svelte_syntax::Parsed;

#[global_allocator]
static ALLOCATOR: rsvelte_command_line::Allocator = rsvelte_command_line::Allocator;

/// A compile task under the name of its official output with the option.
struct Async<T> {
    task: T,
    identifier: &'static str,
}

impl<T: Task> Task for Async<T> {
    fn identifier(&self) -> &'static str {
        self.identifier
    }

    /// As `appliesTo` in `tools/oracle/tasks/svelte-compile-async.ts`.
    fn applies(&self, document: &Document) -> bool {
        self.task.applies(document) && names_await(&document.text)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        self.task.run(context, out);
    }
}

/// `/\bawait\b/`
fn names_await(text: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices("await")
        .any(|(at, name)| !text[..at].ends_with(word) && !text[at + name.len()..].starts_with(word))
}

/// Reports a legacy component, which rsvelte leaves to the official compiler.
struct LegacyComponent;

impl Task for LegacyComponent {
    fn identifier(&self) -> &'static str {
        "test.svelte.legacy"
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        if let (Ok(component), Some(resolution), Some(warned)) = (
            context.get::<Parsed>(),
            context.get::<Resolved>(),
            context.get::<Warned>(),
        ) && legacy_syntax(component, resolution, context.source_text(), warned.runes).is_some()
        {
            let found =
                Diagnostic::error("legacy_component", "a legacy component", Span::new(0, 0));
            out.diagnostics.push(found);
        }
    }
}

const COMPONENTS: [(&str, Target, Development); 4] = [
    (
        "svelte.compile.async/client",
        Target::Client,
        Development {
            dev: false,
            hmr: false,
        },
    ),
    (
        "svelte.compile.async/server",
        Target::Server,
        Development {
            dev: false,
            hmr: false,
        },
    ),
    (
        "svelte.compile.async/client-dev",
        Target::Client,
        Development::DEV,
    ),
    (
        "svelte.compile.async/server-dev",
        Target::Server,
        Development::DEV,
    ),
];

const MODULES: [(&str, Target, bool); 4] = [
    ("svelte.compileModule.async/client", Target::Client, false),
    ("svelte.compileModule.async/server", Target::Server, false),
    (
        "svelte.compileModule.async/client-dev",
        Target::Client,
        true,
    ),
    (
        "svelte.compileModule.async/server-dev",
        Target::Server,
        true,
    ),
];

fn main() -> ExitCode {
    let mut registry = Registry::new();
    let configuration = Configuration {
        experimental_async: true,
        ..Configuration::default()
    };
    rsvelte_svelte_compile::register_with_configuration(&mut registry, configuration);
    registry.task(LegacyComponent);
    for (identifier, target, development) in COMPONENTS {
        let task = Compile::new(target, development);
        registry.task(Async { task, identifier });
    }
    for (identifier, target, dev) in MODULES {
        let task = CompileModule { target, dev };
        registry.task(Async { task, identifier });
    }
    let tasks = (COMPONENTS.iter().map(|c| c.0)).chain(MODULES.iter().map(|m| m.0));
    tasks
        .fold(Conformance::new("svelte", registry), Conformance::compare)
        .out_of_scope("test.svelte.legacy")
        .run()
}
