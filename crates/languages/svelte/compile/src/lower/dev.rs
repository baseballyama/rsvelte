//! What a development build adds: where each node came from, for the runtime's messages.

use std::cell::{Cell, OnceCell};

use oxc_ast::ast::{Argument, Expression, Statement};
use rsvelte_kernel::source::positions::{LineIndex, Span};
use rsvelte_svelte_semantic::warnings::Ignores;

use super::Builder;

/// What a development build's script and template lowering share: the source's lines, and
/// whether something checks a prop's mutation (upstream `analysis.needs_mutation_validation`).
pub(super) struct Tracker<'s> {
    pub(super) source_text: &'s str,
    filename: &'s str,
    lines: OnceCell<LineIndex>,
    pub(super) mutation_validation: Cell<bool>,
    /// Upstream `analysis.tracing`: an `$inspect.trace` asks the runtime to trace.
    pub(super) tracing: Cell<bool>,
    ignores: &'s Ignores,
}

impl<'s> Tracker<'s> {
    pub(super) const fn new(source_text: &'s str, filename: &'s str, ignores: &'s Ignores) -> Self {
        Self {
            source_text,
            filename,
            ignores,
            lines: OnceCell::new(),
            mutation_validation: Cell::new(false),
            tracing: Cell::new(false),
        }
    }

    /// Upstream `is_ignored`: whether a `svelte-ignore` naming `code` covers the node at `span`.
    pub(super) fn ignored(&self, span: Span, code: &str) -> bool {
        self.ignores.covers(span, code)
    }

    /// [`Self::ignored`] for a script node.
    pub(super) fn script_ignored(&self, span: oxc_span::Span, code: &str) -> bool {
        self.ignored(rsvelte_typescript_tree::document_span(span), code)
    }

    /// Upstream `locate_node`: `file:line:column`, a `/` followed by a zero-width space so that
    /// a console does not link it.
    pub(super) fn locate_node(&self, offset: u32) -> String {
        let (line, column) = self.locate(offset);
        let file = self.filename.replace('\\', "/").replace('/', "/\u{200b}");
        format!("{file}:{line}:{column}")
    }

    /// Upstream `locator`: the 1-based line and the UTF-16 column of `offset`.
    pub(super) fn locate(&self, offset: u32) -> (u32, u32) {
        let at = (self.lines)
            .get_or_init(|| LineIndex::new(self.source_text))
            .line_column(offset);
        // Upstream drops a byte order mark before it parses.
        let bom = at.line == 1 && self.source_text.starts_with('\u{feff}');
        (at.line, at.column.saturating_sub(u32::from(bom)))
    }
}

/// `Component[$.FILENAME] = 'filename'`, which the runtime names the component's file by.
pub(super) fn filename<'o>(b: &Builder<'o>, component: &str, filename: &str) -> Statement<'o> {
    let path = filename.replace('\\', "/");
    b.statement(b.assign_member(file_of(b, component), b.string(&path)))
}

/// `Component.render = function () { throw … }`, which tells a caller of Svelte 4's API that
/// a component is no longer a class.
pub(super) fn render_removed<'o>(b: &Builder<'o>, component: &str) -> Statement<'o> {
    let message = "Component.render(...) is no longer valid in Svelte 5. See \
        https://svelte.dev/docs/svelte/v5-migration-guide#Components-are-no-longer-classes for \
        more information";
    let error = b.new_(b.id("Error"), [b.string(message)]);
    let throw = Statement::new_throw_statement(oxc_span::SPAN, error, b);
    let function = b.function_expression(None, b.parameters([]), [throw], false);
    b.statement(b.assign_member(b.member(b.id(component), "render"), function))
}

/// `Component[$.FILENAME]`.
pub(super) fn file_of<'o>(b: &Builder<'o>, component: &str) -> Expression<'o> {
    b.computed(b.id(component), b.member(b.id("$"), "FILENAME"))
}

/// `(...rest) => body`.
pub(super) fn rest_arrow<'o>(b: &Builder<'o>, rest: &str, body: Expression<'o>) -> Expression<'o> {
    use oxc_ast::ast::{
        ArrowFunctionBody, BindingRestElement, FormalParameterKind, FormalParameterRest,
        FormalParameters,
    };
    let element = BindingRestElement::new(oxc_span::SPAN, b.binding(rest), b);
    let rest = FormalParameterRest::boxed(oxc_span::SPAN, [], element, None, b);
    let parameters = FormalParameters::boxed(
        oxc_span::SPAN,
        FormalParameterKind::ArrowFormalParameters,
        b.vec([]),
        Some(rest),
        b,
    );
    Expression::new_arrow_function_expression(
        oxc_span::SPAN,
        false,
        None,
        parameters,
        None,
        ArrowFunctionBody::from(body),
        b,
    )
}

/// `...argument`, as an argument of a call.
pub(super) fn spread<'o>(b: &Builder<'o>, argument: Expression<'o>) -> Argument<'o> {
    Argument::new_spread_element(oxc_span::SPAN, argument, b)
}

/// `callee(…arguments)`, where an argument may be a spread.
pub(super) fn call<'o>(
    b: &Builder<'o>,
    callee: Expression<'o>,
    arguments: impl IntoIterator<Item = Argument<'o>>,
) -> Expression<'o> {
    Expression::new_call_expression(oxc_span::SPAN, callee, None, b.vec(arguments), false, b)
}
