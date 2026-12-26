//! Scopes, symbols and references over a document's oxc trees, from `oxc_semantic`.
//!
//! The analysis keeps the trees alive beside it, so its nodes and the trees' nodes are the same
//! references. A host language such as Svelte adds its template through an [`oxc_semantic::Host`],
//! so one [`Scoping`] holds the scripts' and the template's symbols.

use oxc_semantic::{AstNodes, Scoping, SemanticBuilder, SemanticBuilderReturn};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_typescript_tree::scratch::{Arenas, Pool};
use rsvelte_typescript_tree::{Locator, ProgramIdentifier, SyntaxError, Tree};

thread_local! {
    static SCOPING_ARENAS: Arenas = const { Arenas::new(Vec::new()) };
}

/// The arenas of [`Scoping`]s, which are smaller than the trees they analyze.
static SCOPINGS: Pool = Pool::new(&SCOPING_ARENAS);

mod cell;
mod walk;

// Only what the tasks read: the whole `oxc_semantic::Semantic` is not covariant once a crate in
// the build turns on oxc's `jsdoc` feature, as `oxc_linter` does.
struct Analyzed<'a> {
    /// `None` only while [`Semantic`] drops, which takes it to give its scoping arena back.
    scoping: Option<Scoping>,
    nodes: AstNodes<'a>,
    /// The errors a module rejects that the parser does not, in source order: `delete x`, a name
    /// declared twice, an octal escape, ….
    syntax_errors: Box<[SyntaxError]>,
    /// Built without its node store, the analysis found what only the store can read: an error
    /// or a name declared twice.
    needs_nodes: bool,
}

impl Analyzed<'_> {
    const fn scoping(&self) -> &Scoping {
        self.scoping.as_ref().expect("taken only while dropping")
    }
}

/// The scope analysis of one document.
pub struct Semantic(cell::Cell);

impl std::fmt::Debug for Semantic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let scoping = self.scoping();
        f.debug_struct("Semantic")
            .field("scopes", &scoping.scopes_len())
            .field("symbols", &scoping.symbols_len())
            .finish_non_exhaustive()
    }
}

impl Semantic {
    /// The builder every analysis starts from: it reports the errors the parsers leave to it,
    /// and the tasks walk to parents.
    #[must_use]
    pub fn builder<'a>() -> SemanticBuilder<'a> {
        // No task reads JSDoc, which `oxc_linter` turns on for the whole build.
        SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(true)
            .with_build_jsdoc(false)
    }

    /// Analyzes what `build` reads of `tree`, which the analysis keeps alive. `build` may adjust
    /// what the builder returns, such as a host language's writes the builder cannot see.
    pub fn build(
        tree: Tree,
        build: impl for<'a> FnOnce(&'a Tree, SemanticBuilder<'a>) -> SemanticBuilderReturn<'a>,
    ) -> Self {
        Self::analyze(tree, (true, true), build)
    }

    /// [`Self::build`] for a reader of the errors alone, whose analysis records no references
    /// and builds the node store only when an error or a name declared twice needs it.
    fn errors_of(
        tree: Tree,
        build: impl for<'a> Fn(&'a Tree, SemanticBuilder<'a>) -> SemanticBuilderReturn<'a>,
    ) -> Self {
        let semantic = Self::analyze(tree.clone(), (false, false), &build);
        if !semantic.analyzed().needs_nodes {
            return semantic;
        }
        // Gives the scoping arena back before the analysis that replaces it takes one.
        drop(semantic);
        Self::analyze(tree, (true, false), build)
    }

    fn analyze(
        tree: Tree,
        (nodes, references): (bool, bool),
        build: impl for<'a> FnOnce(&'a Tree, SemanticBuilder<'a>) -> SemanticBuilderReturn<'a>,
    ) -> Self {
        Self(cell::Cell::new(tree, |tree| {
            let builder = Self::builder()
                .with_build_nodes(nodes)
                .with_references(references)
                .with_scoping_allocator(SCOPINGS.take());
            let analysis = build(tree, builder);
            let needs_nodes = !nodes
                && (analysis.diagnostics.errors().next().is_some()
                    || analysis
                        .semantic
                        .scoping()
                        .redeclared_symbols()
                        .next()
                        .is_some());
            let syntax_errors = if needs_nodes {
                Box::default()
            } else {
                syntax_errors(tree, &analysis)
            };
            let (scoping, nodes) = analysis.semantic.into_scoping_and_nodes();
            Analyzed {
                scoping: Some(scoping),
                nodes,
                syntax_errors,
                needs_nodes,
            }
        }))
    }

    /// Analyzes one program of `tree`, such as a `.ts` file.
    #[must_use]
    pub fn program(tree: Tree, program: ProgramIdentifier) -> Self {
        Self::build(tree, |tree, builder| {
            builder.build(tree.get_program(program))
        })
    }

    fn analyzed(&self) -> &Analyzed<'_> {
        self.0.borrow_dependent()
    }

    #[must_use]
    pub fn tree(&self) -> &Tree {
        self.0.borrow_owner()
    }

    #[must_use]
    pub fn scoping(&self) -> &Scoping {
        self.analyzed().scoping()
    }

    /// The first error a module rejects that the parser does not report.
    #[must_use]
    pub fn syntax_error(&self) -> Option<&Diagnostic> {
        self.javascript_syntax_error()
            .map(|error| &error.diagnostic)
    }

    /// [`Self::syntax_error`], as a syntax error of the tree.
    #[must_use]
    pub fn javascript_syntax_error(&self) -> Option<&SyntaxError> {
        self.javascript_syntax_errors().first()
    }

    /// Every error a module rejects that the parser does not report, in source order.
    #[must_use]
    pub fn javascript_syntax_errors(&self) -> &[SyntaxError] {
        &self.0.borrow_dependent().syntax_errors
    }

    /// Every node with its parent and scope.
    #[must_use]
    pub fn nodes(&self) -> &AstNodes<'_> {
        &self.analyzed().nodes
    }
}

/// The errors of `analysis` a module rejects that the parser does not, in source order.
fn syntax_errors(tree: &Tree, analysis: &SemanticBuilderReturn<'_>) -> Box<[SyntaxError]> {
    let mut errors = analysis.diagnostics.errors().peekable();
    if errors.peek().is_none() {
        return Box::default();
    }
    // Each error reads only the nodes around and in its labels.
    let nodes = walk::ByStart::new(analysis.semantic.nodes());
    let visit = |locator: &mut Locator| nodes.visit(locator);
    let text = tree.source_text();
    let mut reported: Box<[SyntaxError]> = errors
        .filter(|error| tree.reports(error, visit))
        .map(|error| rsvelte_typescript_tree::syntax_error([error.clone()], text, &[], 0, 0))
        .collect();
    // oxc checks the programs one after another.
    reported.sort_by_key(SyntaxError::reported_at);
    reported
}

// The scoping arena goes back to this thread's pool, as the tree's arena does.
impl Drop for Semantic {
    fn drop(&mut self) {
        let scoping = self
            .0
            .with_dependent_mut(|_, analyzed| analyzed.scoping.take());
        if let Some(scoping) = scoping {
            SCOPINGS.give_back(scoping.into_allocator());
        }
    }
}

mod acorn_exports;
mod acorn_scope;
mod parts;
pub use parts::empty_program;
#[cfg(test)]
mod tests;
