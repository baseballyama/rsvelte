use std::path::Path;

use oxc_ast::ast::{BindingIdentifier, IdentifierName, IdentifierReference};
use oxc_ast_visit::Visit;
use oxc_span::SourceType;
use rsvelte_kernel::computation::database::{Artifact, DocumentContext};
use rsvelte_kernel::computation::plugins::Plugin;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::Span;

use crate::{ProgramIdentifier, Tree};

fn extension(document: &Document) -> Option<&str> {
    Path::new(&document.path).extension()?.to_str()
}

/// A JavaScript or TypeScript module without JSX, which the shared tasks print and check.
#[must_use]
pub fn matches(document: &Document) -> bool {
    matches!(
        extension(document),
        Some("js" | "mjs" | "cjs" | "ts" | "mts" | "cts")
    )
}

#[must_use]
pub fn is_typescript(document: &Document) -> bool {
    matches!(extension(document), Some("ts" | "mts" | "cts"))
}

/// A `.jsx` or `.tsx` module. [`Parsed`] reads its JSX; the tasks [`matches()`] selects do not.
#[must_use]
pub fn is_jsx(document: &Document) -> bool {
    matches!(extension(document), Some("jsx" | "tsx"))
}

/// A JavaScript or TypeScript file parsed as one program.
#[derive(Debug)]
pub struct Script {
    pub tree: Tree,
    pub root: ProgramIdentifier,
}

/// The tree of a standalone JavaScript or TypeScript file.
#[derive(Debug)]
pub struct Parsed;

impl Artifact for Parsed {
    type Output = Result<Script, Diagnostic>;

    const NAME: &'static str = "ts.tree";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let (tree, root) = Tree::program(context.document, source_type(context.document)?)?;
        Ok(Script { tree, root })
    }
}

/// The tree of a standalone file as TypeScript's `transpileModule` reads it, stopped only by an
/// error tsc's parser reports, for an emit when [`Parsed`] fails.
#[derive(Debug)]
pub struct ParsedForEmit;

impl Artifact for ParsedForEmit {
    type Output = Result<Script, Diagnostic>;

    const NAME: &'static str = "ts.tree.emit";

    fn compute(context: &DocumentContext<'_>) -> Self::Output {
        let source_type = source_type(context.document)?;
        let (tree, root) = Tree::build(&context.document.text, |builder| {
            builder.leave_checker_unchecked();
            let whole = Span::new(0, builder.source_text().len() as u32);
            builder
                .program(whole, source_type)
                .map_err(Diagnostic::from)
        })?;
        // A recovery that left a name it could not read prints text the file never held.
        let mut placeholder = Placeholder(None);
        placeholder.visit_program(tree.get_program(root));
        if let Some(hole) = placeholder.0 {
            let errors = tree.unchecked_errors();
            debug_assert!(!errors.is_empty(), "only a recovery leaves a name empty");
            // The recovery's error labels what ends where the name would be.
            let at_hole = (errors.iter()).find(|error| error.diagnostic.span.end_offset == hole);
            if let Some(error) = at_hole.or_else(|| errors.first()) {
                return Err(error.diagnostic.clone());
            }
        }
        Ok(Script { tree, root })
    }
}

/// Where a tree first holds a name with no text, which oxc puts where a recovered node has none.
struct Placeholder(Option<u32>);

impl Placeholder {
    fn name(&mut self, name: &str, at: oxc_span::Span) {
        if name.is_empty() {
            self.0.get_or_insert(at.start);
        }
    }
}

impl<'a> Visit<'a> for Placeholder {
    fn visit_identifier_name(&mut self, it: &IdentifierName<'a>) {
        self.name(&it.name, it.span);
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        self.name(&it.name, it.span);
    }

    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
        self.name(&it.name, it.span);
    }
}

fn source_type(document: &Document) -> Result<SourceType, Diagnostic> {
    // oxc reads TypeScript and declaration files (`.d.ts`) from the extension.
    let source_type = SourceType::from_path(Path::new(&document.path)).map_err(|error| {
        Diagnostic::error("unknown_extension", error.to_string(), Span::new(0, 0))
    })?;
    // Prettier reads `export` in a `.cjs` file too; only Node decides what a module is.
    Ok(if source_type.is_commonjs() {
        source_type.with_unambiguous(true)
    } else {
        source_type
    })
}

pub(crate) static PLUGIN: Plugin = Plugin {
    identifier: "typescript.tree",
    version: env!("CARGO_PKG_VERSION"),
    dependencies: &[],
};

pub fn register(registry: &mut Registry) {
    registry.plugin(&PLUGIN);
    registry.artifact::<Parsed>();
    registry.artifact::<ParsedForEmit>();
}
