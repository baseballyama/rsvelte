use oxc_allocator::ArenaBox;
use oxc_ast::ast::{Expression, FormalParameters, IdentifierReference, Statement};
use oxc_ast_visit::VisitMut;
use rsvelte_svelte_semantic::analyze::ExpressionMetadata;
use rsvelte_typescript_tree::ExpressionIdentifier;

use super::{ClientCompilationContext, NodeVar};
use crate::lower::Builder;
use crate::lower::async_arrow::{Body, async_arrow};
use crate::lower::builder::Runtime;
use crate::lower::derived::calls_reassigned;
use crate::lower::suspension::{Blockers, Suspension};

/// Upstream's `Memoizer`: the memoized expressions of one render effect or one component's props,
/// and what the effect or the component waits for.
#[derive(Default)]
pub(super) struct Memo<'o> {
    /// The values that do not await, `$0`, `$1`, ….
    sync: Vec<Memoized<'o>>,
    /// Those that do, whose names follow the others'.
    awaited: Vec<Expression<'o>>,
    pub(super) blockers: Blockers,
    /// A component reads each value from a derived (`$.get($0)`), a render effect as a parameter.
    derived: bool,
    /// Upstream's slot waits only for what its memoized values need.
    ignores_inline: bool,
}

struct Memoized<'o> {
    value: Expression<'o>,
    name: String,
    /// Whether the callback of a derived must read the function that `value` calls again.
    reassigned: bool,
}

/// The arguments of an effect that computes memoized values, and the callback that takes them.
pub(super) struct Effect<'o> {
    pub(super) parameters: ArenaBox<'o, FormalParameters<'o>>,
    /// The functions that compute the values, those that await apart, then what the effect waits
    /// for: each absent when there is none.
    pub(super) values: [Option<Expression<'o>>; 3],
}

/// What an effect takes: its `callback` and the `values` of [`Effect`].
pub(super) fn effect_arguments<'o>(
    callback: Expression<'o>,
    [sync, awaited, blockers]: [Option<Expression<'o>>; 3],
) -> Vec<Option<Expression<'o>>> {
    vec![Some(callback), sync, awaited, blockers]
}

/// The name of an awaited value until every other value is known.
const AWAITED: char = '#';

impl<'o> Memo<'o> {
    pub(super) fn derived() -> Self {
        Self {
            derived: true,
            ..Self::default()
        }
    }

    pub(super) fn slot() -> Self {
        Self {
            ignores_inline: true,
            ..Self::derived()
        }
    }

    /// An empty one that is read the same way.
    pub(super) fn sibling(&self) -> Self {
        Self {
            derived: self.derived,
            ..Self::default()
        }
    }

    /// Whether what reads the values waits for something.
    pub(super) const fn suspends(&self) -> bool {
        !self.awaited.is_empty() || !self.blockers.is_empty()
    }

    /// Keeps `value` and returns how to read it.
    fn keep(
        &mut self,
        b: &Builder<'o>,
        value: Expression<'o>,
        reassigned: bool,
        awaits: bool,
    ) -> Expression<'o> {
        let read = if awaits {
            self.awaited.push(value);
            b.id(&format!("{AWAITED}{}", self.awaited.len() - 1))
        } else {
            let name = format!("${}", self.sync.len());
            let read = b.id(&name);
            self.sync.push(Memoized {
                value,
                name,
                reassigned,
            });
            read
        };
        if self.derived {
            b.runtime("get", [read])
        } else {
            read
        }
    }

    /// Names the awaited values, now that they are numbered, in the statements that read them.
    fn name_awaited(&self, b: &Builder<'o>, name: impl FnOnce(&mut NameAwaited<'_, 'o>)) {
        if !self.awaited.is_empty() {
            name(&mut NameAwaited {
                b,
                first: self.sync.len(),
            });
        }
    }

    /// Upstream `Memoizer.apply` for an effect that runs `update`.
    pub(super) fn into_effect(
        self,
        context: &ClientCompilationContext<'_, 'o>,
        update: &mut [Statement<'o>],
    ) -> Effect<'o> {
        self.name_awaited(context.b, |names| names.visit_statements_in(update));
        self.effect(context)
    }

    /// [`Self::into_effect`] of an effect that evaluates `value`.
    pub(super) fn into_effect_of(
        self,
        context: &ClientCompilationContext<'_, 'o>,
        value: &mut Expression<'o>,
    ) -> Effect<'o> {
        self.name_awaited(context.b, |names| names.visit_expression(value));
        self.effect(context)
    }

    fn effect(self, context: &ClientCompilationContext<'_, 'o>) -> Effect<'o> {
        let b = context.b;
        let first = self.sync.len();
        let awaited: Vec<_> = (first..first + self.awaited.len())
            .map(|i| format!("${i}"))
            .collect();
        let names = self.sync.iter().map(|m| &m.name).chain(&awaited);
        let parameters = b.parameters(names.map(String::as_str));
        let blockers = context.blockers(&self.blockers);
        let awaited = awaited_values(b, self.awaited);
        let sync = (!self.sync.is_empty()).then(|| {
            let thunks = self.sync.into_iter();
            b.array(thunks.map(|m| b.arrow(b.parameters([]), m.value)))
        });
        Effect {
            parameters,
            values: [sync, awaited, blockers],
        }
    }
}

/// `[async () => value, …]`
fn awaited_values<'o>(b: &Builder<'o>, values: Vec<Expression<'o>>) -> Option<Expression<'o>> {
    (!values.is_empty()).then(|| {
        let values = values.into_iter();
        b.array(values.map(|value| async_arrow(b, b.parameters([]), Body::Expression(value))))
    })
}

struct NameAwaited<'b, 'o> {
    b: &'b Builder<'o>,
    first: usize,
}

impl<'o> NameAwaited<'_, 'o> {
    fn visit_statements_in(&mut self, statements: &mut [Statement<'o>]) {
        for statement in statements {
            self.visit_statement(statement);
        }
    }
}

impl<'o> VisitMut<'o> for NameAwaited<'_, 'o> {
    fn visit_identifier_reference(&mut self, it: &mut IdentifierReference<'o>) {
        if let Some(index) = it.name.strip_prefix(AWAITED)
            && let Ok(index) = index.parse::<usize>()
        {
            it.name = self.b.str(&format!("${}", self.first + index)).into();
        }
    }
}

impl<'o> ClientCompilationContext<'_, 'o> {
    pub(super) fn suspension(&self, e: ExpressionIdentifier) -> Suspension {
        self.waits.of(e)
    }

    /// The promises `blockers` as an array, unless there are none.
    pub(super) fn blockers(&self, blockers: &Blockers) -> Option<Expression<'o>> {
        (!blockers.is_empty()).then(|| self.waits.array(self.b, blockers))
    }

    /// Upstream `Memoizer.add`: `value` stays inline unless `source` calls a function or awaits,
    /// or holds state when `if_state`.
    pub(super) fn memoize(
        &self,
        memo: &mut Memo<'o>,
        source: ExpressionIdentifier,
        value: Expression<'o>,
        if_state: bool,
    ) -> Expression<'o> {
        let meta = self.an.meta(source);
        let source = self
            .javascript
            .get_expression(source)
            .get_inner_expression();
        let has_call = meta.has_call || if_state && meta.has_state;
        self.memoize_argument(memo, source, ExpressionMetadata { has_call, ..meta }, value)
    }

    /// [`Self::memoize`] for the argument `source` of a render tag, which `meta` describes.
    pub(super) fn memoize_argument(
        &self,
        memo: &mut Memo<'o>,
        source: &Expression<'_>,
        meta: ExpressionMetadata,
        value: Expression<'o>,
    ) -> Expression<'o> {
        let Suspension { awaits, blockers } = self.waits.of_expression(source);
        let keeps = awaits || meta.has_call;
        if keeps || !memo.ignores_inline {
            memo.blockers.extend(&blockers);
        }
        if keeps {
            memo.keep(self.b, value, calls_reassigned(self.res, source), awaits)
        } else {
            value
        }
    }

    /// [`Self::memoize`] for a value built from code that is no template expression of its own.
    pub(super) fn memoize_built(
        &self,
        memo: &mut Memo<'o>,
        suspension: &Suspension,
        value: Expression<'o>,
    ) -> Expression<'o> {
        memo.blockers.extend(&suspension.blockers);
        memo.keep(self.b, value, false, suspension.awaits)
    }

    /// What a component, a slot or a render tag at `node` runs: `statements`, once what they wait
    /// for is ready. The deriveds of the memoized values follow the first `snippets` of them. They
    /// call the node `anchor`.
    pub(super) fn memoized(
        &self,
        mut memo: Memo<'o>,
        node: &NodeVar,
        anchor: &str,
        mut statements: Vec<Statement<'o>>,
        snippets: usize,
        standalone: bool,
    ) -> Vec<Statement<'o>> {
        let b = self.b;
        memo.name_awaited(b, |names| names.visit_statements_in(&mut statements));
        let sync = std::mem::take(&mut memo.sync);
        let first = sync.len();
        let deriveds = sync.into_iter().map(|m| {
            let thunk = if m.reassigned {
                b.arrow(b.parameters([]), m.value)
            } else {
                b.thunk(m.value)
            };
            b.let_(&m.name, Some(b.runtime("derived", [thunk])))
        });
        statements.splice(snippets..snippets, deriveds);
        let blockers = self.blockers(&memo.blockers);
        if !memo.suspends() {
            return statements;
        }
        let names = (first..first + memo.awaited.len()).map(|i| format!("${i}"));
        let parameters: Vec<_> = std::iter::once(anchor.to_owned()).chain(names).collect();
        let parameters = b.parameters(parameters.iter().map(String::as_str));
        let call = b.runtime_some(
            "async",
            vec![
                Some(node.id(b)),
                blockers,
                awaited_values(b, memo.awaited),
                Some(b.arrow_block(parameters, statements, false)),
            ],
        );
        let mut statements = vec![b.statement(call)];
        if standalone {
            statements.push(b.statement(b.runtime("next", [])));
        }
        statements
    }

    /// How a block reads the value of its expression, and what `$.async` awaits for it: an awaited
    /// one is in the signal `name`.
    pub(super) fn awaited(
        &self,
        suspension: &Suspension,
        value: Expression<'o>,
        name: &str,
    ) -> (Expression<'o>, Option<Expression<'o>>) {
        let b = self.b;
        if suspension.awaits {
            (b.runtime("get", [b.id(name)]), Some(value))
        } else {
            (value, None)
        }
    }

    /// Upstream's `$.async` around a block at `node`, whose `statements` read the value its
    /// expression awaits, `value`, from the signal `name`.
    pub(super) fn suspended(
        &self,
        node: &NodeVar,
        suspension: &Suspension,
        value: Option<Expression<'o>>,
        name: &str,
        statements: Vec<Statement<'o>>,
    ) -> Statement<'o> {
        let b = self.b;
        let mut parameters = vec![node.name()];
        parameters.extend(value.is_some().then_some(name));
        let render = b.arrow_block(b.parameters(parameters), statements, false);
        let value = value.map_or_else(
            || b.void0(),
            |value| b.array([async_arrow(b, b.parameters([]), Body::Expression(value))]),
        );
        let blockers = self.waits.array(b, &suspension.blockers);
        b.statement(b.runtime("async", [node.id(b), blockers, value, render]))
    }

    /// `$.run_after_blockers(blockers, () => { statement })`, where `suspension` waits.
    pub(super) fn after_blockers(
        &self,
        suspension: &Suspension,
        statement: Statement<'o>,
    ) -> Statement<'o> {
        let b = self.b;
        let Some(blockers) = self.blockers(&suspension.blockers) else {
            return statement;
        };
        let run = b.arrow_block(b.parameters([]), [statement], false);
        b.statement(b.runtime("run_after_blockers", [blockers, run]))
    }

    /// `effect` in a template effect that waits for `blockers`.
    pub(super) fn effect_after(
        &self,
        blockers: Expression<'o>,
        effect: Expression<'o>,
    ) -> Statement<'o> {
        let b = self.b;
        let arguments = [effect, b.array([]), b.array([]), blockers];
        b.statement(b.runtime("template_effect", arguments))
    }
}
