//! What each template expression waits for: its own `await`s, and the promises of the names it
//! reads.

use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{Expression, IdentifierReference, TSType, VariableDeclaration};
use oxc_ast_visit::Visit;
use oxc_semantic::SymbolId;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Children, CompilerNodeIdentifier, CompilerSyntaxTree, NodeKind,
};
use rsvelte_svelte_semantic::resolve::Resolution;
use rsvelte_typescript_tree::{ExpressionIdentifier, PatternIdentifier, Tree};
use rustc_hash::FxHashMap;

use super::Builder;
use super::async_arrow::{awaits, declarator_awaits};
use super::blockers::{Blocker, InstanceBody, Run};
use super::names::Names;
use crate::input::CompileInput;

/// Upstream's `has_await` and `blockers` of an expression.
#[derive(Clone, Debug, Default)]
pub(super) struct Suspension {
    pub(super) awaits: bool,
    pub(super) blockers: Blockers,
}

impl Suspension {
    pub(super) const fn is_async(&self) -> bool {
        self.awaits || !self.blockers.0.is_empty()
    }

    pub(super) fn merge(&mut self, other: &Self) {
        self.awaits |= other.awaits;
        self.blockers.extend(&other.blockers);
    }
}

/// The promises some code waits for, each once, in the order their names are read.
#[derive(Clone, Debug, Default)]
pub(super) struct Blockers(Vec<Blocker>);

impl Blockers {
    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn insert(&mut self, blocker: Blocker) {
        if !self.0.contains(&blocker) {
            self.0.push(blocker);
        }
    }

    pub(super) fn extend(&mut self, others: &Self) {
        others.0.iter().for_each(|&blocker| self.insert(blocker));
    }

    fn exceeds(&self, other: &Self) -> bool {
        self.0.iter().any(|blocker| !other.0.contains(blocker))
    }
}

/// A template declaration that runs as a step of its fragment's.
#[derive(Debug)]
pub(super) struct Scheduled {
    fragment: u32,
    /// What it waits for besides the fragment's steps before it.
    outside: Blockers,
}

/// What the names of a component wait for.
#[derive(Debug)]
pub(super) struct Waits<'c> {
    /// Whether anything may: `experimental.async` is on and the source has an `await`.
    suspends: bool,
    javascript: &'c Tree,
    res: &'c Resolution,
    /// How the instance script runs, when it may await.
    instance: Option<&'c InstanceBody>,
    /// The names the template's declarations declare.
    declared: FxHashMap<SymbolId, Blocker>,
    /// The name of each fragment's list of promises.
    fragments: Vec<String>,
    scheduled: FxHashMap<CompilerNodeIdentifier, Scheduled>,
}

impl<'c> Waits<'c> {
    /// Names a list of promises for each fragment that needs one, in the order upstream's
    /// analysis meets them.
    pub(super) fn new(
        input: &CompileInput<'c>,
        res: &'c Resolution,
        instance: Option<&'c InstanceBody>,
        names: &Names<'_>,
    ) -> Self {
        let mut waits = Self {
            suspends: input.experimental_async && res.awaits(),
            javascript: input.component.javascript,
            res,
            instance,
            declared: FxHashMap::default(),
            fragments: Vec::new(),
            scheduled: FxHashMap::default(),
        };
        if waits.suspends {
            let tree = input.component.compiler_syntax_tree;
            waits.schedule(tree, tree.root, names);
        }
        waits
    }

    pub(super) const fn suspends(&self) -> bool {
        self.suspends
    }

    /// Upstream `mark_async_declaration` over the declarations of a fragment and those in it.
    fn schedule(&mut self, tree: &CompilerSyntaxTree, fragment: Children, names: &Names<'_>) {
        // The fragment's list, with how many steps it has so far.
        let mut run: Option<(u32, u32)> = None;
        for &child in tree.children(fragment) {
            let (declaration, suspension) = match tree.node(child).kind {
                NodeKind::Const { declaration } => {
                    let declaration = self.javascript.get_declaration(declaration);
                    let init = declaration.declarations[0].init.as_ref();
                    let suspension = init.map(|init| Suspension {
                        awaits: awaits(init),
                        blockers: self.collect_each(|reads| reads.visit_expression(init)),
                    });
                    (declaration, suspension)
                }
                NodeKind::Declaration { declaration } => {
                    let declaration = self.javascript.get_declaration(declaration);
                    (declaration, Some(self.of_declaration(declaration)))
                }
                _ => {
                    for list in tree.child_lists(child) {
                        self.schedule(tree, list, names);
                    }
                    continue;
                }
            };
            let Suspension {
                awaits,
                blockers: mut outside,
            } = suspension.unwrap_or_default();
            if let Some((fragment, _)) = run {
                (outside.0).retain(|blocker| blocker.run != Run::Fragment(fragment));
            }
            if !awaits && run.is_none() && outside.is_empty() {
                continue;
            }
            let (fragment, steps) = run.get_or_insert_with(|| {
                self.fragments.push(names.unique("promises"));
                (index(self.fragments.len() - 1), 0)
            });
            *steps += u32::from(!outside.is_empty()) + 1;
            let blocker = Blocker::of_fragment(*fragment, *steps - 1);
            for name in
                (declaration.declarations.iter()).flat_map(|d| d.id.get_binding_identifiers())
            {
                self.declared.insert(name.symbol_id(), blocker);
            }
            let fragment = *fragment;
            self.scheduled
                .insert(child, Scheduled { fragment, outside });
        }
    }

    pub(super) fn of(&self, e: ExpressionIdentifier) -> Suspension {
        if !self.suspends {
            return Suspension::default();
        }
        self.of_expression(self.javascript.get_expression(e))
    }

    pub(super) fn of_expression(&self, e: &Expression<'_>) -> Suspension {
        if !self.suspends {
            return Suspension::default();
        }
        Suspension {
            awaits: awaits(e),
            blockers: self.collect(|reads| reads.visit_expression(e)),
        }
    }

    /// The promises of each name of a `{@debug}`, one named twice included.
    pub(super) fn of_each(&self, names: &[ExpressionIdentifier]) -> Blockers {
        Blockers(
            names
                .iter()
                .flat_map(|&name| self.of(name).blockers.0)
                .collect(),
        )
    }

    /// [`Self::of`] the expression of a block that binds `patterns`, whose defaults may read
    /// names too.
    pub(super) fn of_block(
        &self,
        e: ExpressionIdentifier,
        patterns: impl IntoIterator<Item = Option<PatternIdentifier>>,
    ) -> Suspension {
        let mut suspension = self.of(e);
        suspension.blockers.extend(&self.collect(|reads| {
            for pattern in patterns.into_iter().flatten() {
                reads.visit_binding_pattern(&self.javascript.get_pattern(pattern).pattern);
            }
        }));
        suspension
    }

    fn of_declaration(&self, declaration: &VariableDeclaration<'_>) -> Suspension {
        Suspension {
            awaits: declaration.declarations.iter().any(declarator_awaits),
            blockers: self.collect_each(|reads| reads.visit_variable_declaration(declaration)),
        }
    }

    /// What the names met in `walk` wait for.
    pub(super) fn collect(&self, walk: impl FnOnce(&mut Reads<'_, '_>)) -> Blockers {
        let mut blockers = Blockers::default();
        blockers.extend(&self.collect_each(walk));
        blockers
    }

    /// [`Self::collect`], where names that wait for the same promise each bring it, as upstream
    /// lists them for a declaration.
    fn collect_each(&self, walk: impl FnOnce(&mut Reads<'_, '_>)) -> Blockers {
        let mut reads = Reads {
            waits: self,
            names: Vec::new(),
            blockers: Vec::new(),
        };
        if self.suspends {
            walk(&mut reads);
        }
        Blockers(reads.blockers)
    }

    /// Whether the value of `name` comes from a step.
    pub(super) fn blocks(&self, name: &IdentifierReference<'_>) -> bool {
        self.blocker(name).is_some()
    }

    fn blocker(&self, name: &IdentifierReference<'_>) -> Option<Blocker> {
        let blocker = self.res.symbol(name).map_or_else(
            || self.instance?.stores.get(name.name.as_str()),
            |symbol| {
                let declared = self.declared.get(&symbol);
                declared.or_else(|| self.instance?.symbols.get(&symbol))
            },
        );
        blocker.copied()
    }

    /// Whether a store subscription waits, so that its teardown is not yet known to be needed.
    pub(super) fn blocks_store(&self) -> bool {
        (self.instance).is_some_and(|instance| !instance.stores.is_empty())
    }

    /// How the declaration `tag` runs; `None` when it runs at once.
    pub(super) fn scheduled(&self, tag: CompilerNodeIdentifier) -> Option<&Scheduled> {
        self.scheduled.get(&tag)
    }

    /// How many tests of an `{#if}`'s chain one block evaluates: the next one waits for something
    /// that the test before it does not.
    pub(super) fn chained(&self, tests: impl IntoIterator<Item = ExpressionIdentifier>) -> usize {
        let mut tests = tests.into_iter().map(|test| self.of(test));
        let Some(first) = tests.next() else {
            return 0;
        };
        // A test joins the one right before it, and brings along those that joined it.
        let mut previous = first;
        1 + tests
            .take_while(|test| {
                let joins = !test.awaits && !test.blockers.exceeds(&previous.blockers);
                previous.clone_from(test);
                joins
            })
            .count()
    }

    fn read<'o>(&self, b: &Builder<'o>, blocker: Blocker) -> Expression<'o> {
        let run = match blocker.run {
            Run::Instance => "$$promises",
            Run::Fragment(fragment) => &self.fragments[fragment as usize],
        };
        b.computed(b.id(run), b.number(f64::from(blocker.step)))
    }

    /// `[$$promises[0], …]`
    pub(super) fn array<'o>(&self, b: &Builder<'o>, blockers: &Blockers) -> Expression<'o> {
        b.array(blockers.0.iter().map(|&blocker| self.read(b, blocker)))
    }
}

fn index(at: usize) -> u32 {
    u32::try_from(at).expect("a source has fewer fragments than bytes")
}

/// Meets every name some code reads, those in its functions included.
pub(super) struct Reads<'w, 'c> {
    waits: &'w Waits<'c>,
    /// The names met so far that wait: a symbol, or a store by its name.
    names: Vec<(Option<SymbolId>, String)>,
    blockers: Vec<Blocker>,
}

impl<'a> Visit<'a> for Reads<'_, '_> {
    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        if let Some(blocker) = self.waits.blocker(it) {
            let symbol = self.waits.res.symbol(it);
            let store = if symbol.is_none() {
                it.name.as_str()
            } else {
                ""
            };
            if !(self.names.iter()).any(|(s, name)| *s == symbol && name == store) {
                self.names.push((symbol, store.to_owned()));
                self.blockers.push(blocker);
            }
        }
    }

    fn visit_ts_type(&mut self, _: &TSType<'a>) {}
}

/// The steps of a fragment's declarations, as they are lowered.
#[derive(Default)]
pub(super) struct FragmentSteps<'o> {
    fragment: Option<u32>,
    steps: Vec<Expression<'o>>,
}

impl<'o> FragmentSteps<'o> {
    /// The step that assigns what the declaration `scheduled` declares, after one that waits for
    /// what it needs.
    pub(super) fn push(
        &mut self,
        b: &Builder<'o>,
        waits: &Waits<'_>,
        target: crate::input::Target,
        scheduled: &Scheduled,
        step: Expression<'o>,
    ) {
        use super::builder::Runtime;
        use crate::input::Target;

        self.fragment = Some(scheduled.fragment);
        let mut outside: Vec<_> = (scheduled.outside.0.iter())
            .map(|&blocker| waits.read(b, blocker))
            .collect();
        let wait = match (target, outside.len()) {
            (_, 0) => None,
            (_, 1) => outside.pop().map(|blocker| match target {
                Target::Client => b.member(blocker, "promise"),
                Target::Server => blocker,
            }),
            (Target::Client, _) => Some(b.runtime("wait", [b.array(outside)])),
            (Target::Server, _) => {
                Some(b.call(b.member(b.id("Promise"), "all"), [b.array(outside)]))
            }
        };
        self.steps.extend(wait.map(|wait| b.thunk(wait)));
        self.steps.push(step);
    }

    /// [`Self::take`] of a copy.
    pub(super) fn repeat(
        &self,
        b: &Builder<'o>,
        waits: &Waits<'_>,
    ) -> Option<(String, Expression<'o>)> {
        let steps = self.steps.iter();
        Self {
            fragment: self.fragment,
            steps: steps
                .map(|step| step.clone_in_with_semantic_ids(b.allocator()))
                .collect(),
        }
        .take(b, waits)
    }

    /// The name of the list and the steps it runs, unless no declaration is scheduled.
    pub(super) fn take(
        &mut self,
        b: &Builder<'o>,
        waits: &Waits<'_>,
    ) -> Option<(String, Expression<'o>)> {
        let fragment = self.fragment.take()?;
        let steps = b.array(std::mem::take(&mut self.steps));
        Some((waits.fragments[fragment as usize].clone(), steps))
    }
}
