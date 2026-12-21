//! Upstream's development `$inspect.trace`: a function whose body starts with it runs that
//! body through `$.trace(label, () => body)`.

use oxc_allocator::{CloneIn, GetAllocator, TakeIn};
use oxc_ast::AstKind;
use oxc_ast::ast::{Argument, Expression, FunctionBody, PropertyKey, Statement};
use oxc_span::{GetSpan, Span};

use super::ScriptRewrite;
use super::statements::{Inspect, inspect};
use crate::input::Target;
use crate::lower::builder::Runtime;

impl<'o> ScriptRewrite<'_, 'o> {
    /// Upstream `scope.tracing`: the label of the function at `span`, when its body starts with
    /// `$inspect.trace`, its argument or the function's name and place.
    pub(super) fn tracing(
        &self,
        span: Span,
        name: Option<&str>,
        body: Option<&FunctionBody<'o>>,
    ) -> Option<Expression<'o>> {
        let tracker = self.tracker.filter(|_| self.dev)?;
        let first = body?.statements.first()?;
        if inspect(self.res, first) != Some(Inspect::Trace) {
            return None;
        }
        tracker.tracing.set(true);
        if self.target == Target::Server {
            return None;
        }
        let b = self.b;
        let Statement::ExpressionStatement(statement) = first else {
            return None;
        };
        let Expression::CallExpression(call) = statement.expression.get_inner_expression() else {
            return None;
        };
        if let Some(argument) = call.arguments.first().and_then(Argument::as_expression) {
            return Some(b.thunk(argument.clone_in(b.allocator())));
        }
        let label = name
            .map(str::to_owned)
            .or_else(|| self.parent_label(span))
            .unwrap_or_else(|| "trace".to_owned());
        let label = format!("{label} ({})", tracker.locate_node(span.start));
        Some(b.thunk(b.string(&label)))
    }

    /// Upstream `get_function_label` of an unnamed function: what it is passed to or assigned to.
    fn parent_label(&self, span: Span) -> Option<String> {
        let nodes = self.res.semantic().nodes();
        let node = nodes.iter().find(|node| {
            matches!(
                node.kind(),
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_)
            ) && node.kind().span() == span
        })?;
        let parent = nodes
            .ancestor_kinds(node.id())
            .find(|kind| !matches!(kind, AstKind::ParenthesizedExpression(_)))?;
        let source_text = self.tracker?.source_text;
        match parent {
            AstKind::CallExpression(call) => {
                let callee = call.callee.span();
                Some(format!(
                    "{}(...)",
                    &source_text[callee.start as usize..callee.end as usize]
                ))
            }
            AstKind::ObjectProperty(property) => match &property.key {
                PropertyKey::StaticIdentifier(key) => Some(key.name.to_string()),
                _ => None,
            },
            AstKind::VariableDeclarator(declarator) => declarator
                .id
                .get_binding_identifier()
                .map(|id| id.name.to_string()),
            _ => None,
        }
    }

    /// `return $.trace(label, () => body)`, the body already rewritten.
    pub(super) fn traced(
        &self,
        tracing: Expression<'o>,
        body: &mut FunctionBody<'o>,
        is_async: bool,
    ) {
        let b = self.b;
        let statements = body.statements.take_in(b);
        let thunk = b.arrow_block(b.parameters([]), statements, is_async);
        let mut call = b.runtime("trace", [tracing, thunk]);
        if is_async {
            call = Expression::new_await_expression(oxc_span::SPAN, call, b);
        }
        body.statements = b.vec([b.return_(Some(call))]);
    }
}
