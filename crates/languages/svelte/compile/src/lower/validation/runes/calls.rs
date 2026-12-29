//! Upstream's `CallExpression` checks of a rune call.

use oxc_ast::AstKind;
use oxc_ast::ast::{Argument, CallExpression, Expression};
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::resolve::{is_derived_rune, is_state_rune};
use rsvelte_typescript_tree::node_span;

use super::{Body, Parent, Place, RuneWalk};
use crate::input::Target;
use crate::lower::unsupported;
use crate::lower::validation::state_invalid_placement;

impl RuneWalk<'_> {
    /// Upstream's `CallExpression` checks for a rune call, then whether this port lowers it.
    /// A call that ends an optional chain sits in the chain, which is no place for a rune.
    pub(super) fn check_rune(
        &mut self,
        call: &CallExpression<'_>,
        rune: &'static str,
        place: Place,
        chained: bool,
    ) -> Result<(), Diagnostic> {
        let spread = call.arguments.iter().any(Argument::is_spread);
        if rune != "$inspect" && spread {
            return crate::lower::invalid(
                "rune_invalid_spread",
                format!("`{rune}` cannot be called with a spread argument"),
                node_span(call),
            );
        }
        let count = call.arguments.len();
        // Upstream counts the arguments of these before it asks where they are.
        if matches!(rune, "$bindable" | "$host" | "$inspect.trace") {
            check_rune_arguments(call, rune, count)?;
            self.check_rune_placement(call, rune, place)?;
        } else {
            self.check_rune_placement(call, rune, place)?;
            check_rune_arguments(call, rune, count)?;
        }
        let lowered = !chained && !matches!(call.callee, Expression::ChainExpression(_));
        self.refuse_unlowered(call, rune, place, lowered);
        Ok(())
    }

    /// Upstream's placement errors, and its errors for a second `$props()` or `$props.id()`.
    fn check_rune_placement(
        &mut self,
        call: &CallExpression<'_>,
        rune: &'static str,
        place: Place,
    ) -> Result<(), Diagnostic> {
        let parent = place.parent;
        let top = matches!(parent, Parent::Initializer { top: true, .. }) && !place.module;
        let (code, message) = match rune {
            "$bindable" if parent != Parent::PropsDefault => (
                "bindable_invalid_location",
                "`$bindable()` can only be used inside a `$props()` declaration".to_owned(),
            ),
            "$host" if place.module || !self.custom_element => (
                "host_invalid_placement",
                "`$host()` can only be used inside custom element component instances".to_owned(),
            ),
            "$props" | "$props.id" => {
                let met =
                    std::mem::replace(&mut self.props_met[usize::from(rune == "$props.id")], true);
                if met {
                    (
                        "props_duplicate",
                        format!("Cannot use `{rune}()` more than once"),
                    )
                } else if !top
                    || rune == "$props.id"
                        && !matches!(parent, Parent::Initializer { named: true, .. })
                {
                    let code = if rune == "$props" {
                        "props_invalid_placement"
                    } else {
                        "props_id_invalid_placement"
                    };
                    (
                        code,
                        format!(
                            "`{rune}()` can only be used at the top level of components as a \
                                variable declaration initializer"
                        ),
                    )
                } else {
                    return Ok(());
                }
            }
            // `$state.deep` is a value anywhere, a proxy of its argument.
            _ if rune != "$state.deep"
                && (is_state_rune(rune) || is_derived_rune(rune))
                && (!matches!(
                    parent,
                    Parent::Initializer { .. } | Parent::ClassField | Parent::ConstructorAssignment
                ) || self.in_const_tag() && self.frames.len() == 2) =>
            {
                return state_invalid_placement(rune, node_span(call));
            }
            "$effect" | "$effect.pre"
                if !matches!(parent, Parent::Statement(_) | Parent::LoneExpression) =>
            {
                (
                    "effect_invalid_placement",
                    "`$effect()` can only be used as an expression statement".to_owned(),
                )
            }
            "$inspect" | "$inspect().with"
                if !matches!(
                    parent,
                    Parent::Statement(_)
                        | Parent::LoneExpression
                        | Parent::TagExpression
                        | Parent::InspectWithObject
                ) =>
            {
                (
                    "inspect_invalid_placement",
                    "`$inspect(...)` can only be used as a standalone statement or template \
                        expression"
                        .to_owned(),
                )
            }
            "$inspect.trace" => match parent {
                Parent::Statement(Some((
                    Body {
                        generator: true, ..
                    },
                    true,
                ))) => (
                    "inspect_trace_generator",
                    "`$inspect.trace(...)` cannot be used inside a generator function".to_owned(),
                ),
                Parent::Statement(Some((_, true))) => return Ok(()),
                _ => (
                    "inspect_trace_invalid_placement",
                    "`$inspect.trace(...)` must be the first statement of a function body"
                        .to_owned(),
                ),
            },
            _ => return Ok(()),
        };
        crate::lower::invalid(code, &message, node_span(call))
    }

    /// Keeps the first rune call this port does not lower, refused when the walk ends.
    fn refuse_unlowered(
        &mut self,
        call: &CallExpression<'_>,
        rune: &'static str,
        place: Place,
        lowered: bool,
    ) {
        // Upstream splits a destructured state or derived into one declaration per path.
        let destructured = match place.parent {
            // Only a script's rewrite, or a declaration tag's at its top level, has the names its
            // `tmp`, `$$d` and temporaries take. A `{@const}` tag declares no state.
            Parent::Initializer { named: false, .. }
                if is_state_rune(rune) || is_derived_rune(rune) =>
            {
                !match self.frames.as_slice() {
                    [first, ..] if matches!(first.kind, AstKind::Program(_)) => true,
                    [tag, _] => matches!(tag.kind, AstKind::VariableDeclaration(_)),
                    _ => false,
                }
            }
            _ => false,
        };
        let inspected = matches!(
            place.parent,
            Parent::Statement(_) | Parent::LoneExpression | Parent::TagExpression
        );
        let supported = lowered
            && !destructured
            && match rune {
                "$state" | "$state.raw" | "$state.deep" | "$derived" | "$derived.by"
                | "$derived.deep" | "$props" | "$props.id" | "$bindable" | "$effect.pending"
                | "$effect.tracking" | "$effect.root" | "$state.eager" | "$state.snapshot" => true,
                "$host" => self.custom_element,
                "$effect" | "$effect.pre" => {
                    matches!(place.parent, Parent::Statement(_) | Parent::LoneExpression)
                        || self.target == Target::Client
                }
                "$inspect" | "$inspect().with" if self.dev => true,
                // Outside development a statement leaves an empty one and an expression tag
                // nothing. A top-level name initialized with `.with` takes the inspector on the
                // server and is not declared on the client. Upstream breaks the code it prints
                // for any other use.
                "$inspect" => inspected || place.parent == Parent::InspectWithObject,
                "$inspect().with" => {
                    inspected
                        || matches!(
                            place.parent,
                            Parent::Initializer {
                                top: true,
                                named: true,
                                ..
                            }
                        )
                }
                "$inspect.trace" => matches!(place.parent, Parent::Statement(_)),
                _ => false,
            };
        if supported || self.refused.is_some() {
            return;
        }
        let what = if !lowered {
            format!("`{rune}` in an optional chain")
        } else if destructured {
            format!("a destructured `{rune}` declaration")
        } else {
            format!("`{rune}`")
        };
        self.refused = unsupported::<()>(&what, node_span(call)).err();
    }
}

/// Upstream's errors for a rune called with the wrong number of arguments.
fn check_rune_arguments(
    call: &CallExpression<'_>,
    rune: &'static str,
    count: usize,
) -> Result<(), Diagnostic> {
    let expected = match rune {
        "$props" | "$props.id" | "$host" | "$effect.tracking" if count > 0 => {
            return crate::lower::invalid(
                "rune_invalid_arguments",
                format!("`{rune}` cannot be called with arguments"),
                node_span(call),
            );
        }
        "$derived" | "$derived.by" | "$derived.deep" | "$effect" | "$effect.pre"
        | "$effect.root" | "$inspect().with" | "$state.eager" | "$state.snapshot"
            if count != 1 =>
        {
            "exactly one argument"
        }
        "$bindable" | "$state" | "$state.raw" | "$state.deep" | "$inspect.trace" if count > 1 => {
            "zero or one arguments"
        }
        "$inspect" if count < 1 => "one or more arguments",
        _ => return Ok(()),
    };
    crate::lower::invalid(
        "rune_invalid_arguments_length",
        format!("`{rune}` must be called with {expected}"),
        node_span(call),
    )
}
