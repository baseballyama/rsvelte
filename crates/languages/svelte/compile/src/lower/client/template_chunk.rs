use oxc_ast::ast::{Expression, LogicalOperator};
use rsvelte_svelte_semantic::compiler_syntax_tree::Part;
use rsvelte_svelte_semantic::evaluate::Evaluator;
use rsvelte_svelte_syntax::syntax_tree::decode_attribute;
use rsvelte_typescript_tree::JavaScriptString;

use super::{ClientCompilationContext, Memo};
use crate::render_plan::{Item, Text};

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `build_template_chunk`.
    pub(super) fn template_chunk(
        &self,
        values: &[Item],
        memo: &mut Memo<'o>,
        if_state: bool,
    ) -> (Expression<'o>, bool) {
        self.chunk(values, Some(memo), if_state)
    }

    /// [`Self::template_chunk`], memoizing each expression in `memo`, or none without one.
    pub(super) fn chunk(
        &self,
        values: &[Item],
        mut memo: Option<&mut Memo<'o>>,
        if_state: bool,
    ) -> (Expression<'o>, bool) {
        let b = self.b;
        let mut quasis = vec![JavaScriptString::new()];
        let mut expressions: Vec<Expression<'o>> = Vec::new();
        let mut has_state = false;
        for item in values {
            let expression = match item {
                Item::Text { data, .. } => {
                    quasis
                        .last_mut()
                        .expect("never empty")
                        .push_str(data.get(self.source_text, self.compiler_syntax_tree));
                    continue;
                }
                Item::Expression(e) => *e,
                Item::Node(_) | Item::Comment => {
                    unreachable!("sequences hold text and expression tags")
                }
            };
            let source = self
                .javascript
                .get_expression(expression)
                .get_inner_expression();
            match source {
                Expression::StringLiteral(_)
                | Expression::NumericLiteral(_)
                | Expression::BooleanLiteral(_) => {
                    let v = Evaluator::new(self.res).evaluate(source).value;
                    quasis
                        .last_mut()
                        .expect("never empty")
                        .push_string(&v.to_javascript_string());
                    continue;
                }
                Expression::NullLiteral(_) => continue,
                Expression::Identifier(i)
                    if i.name == "undefined" && self.res.symbol(i).is_none() =>
                {
                    continue;
                }
                _ => {}
            }
            let meta = self.an.meta(expression);
            let built = self.expression(expression);
            let mut value = match memo.as_deref_mut() {
                Some(memo) => self.memoize(memo, expression, built, if_state),
                None => built,
            };
            let evaluated = Evaluator::in_scope(self.res, self.scope).evaluate(&value);
            let known = evaluated.is_known.then_some(&evaluated);
            has_state |=
                self.suspension(expression).is_async() || meta.has_state && known.is_none();
            if values.len() == 1 {
                if let Some(k) = known {
                    value = b.javascript_string(&k.value.to_template_string());
                }
                return (value, has_state);
            }
            if let Expression::LogicalExpression(logical) = &mut value
                && matches!(
                    logical.operator,
                    LogicalOperator::Coalesce | LogicalOperator::Or
                )
                && logical.right.is_null()
            {
                logical.right = b.string("");
            }
            if let Some(k) = known {
                let s = k.value.to_template_string();
                quasis.last_mut().expect("never empty").push_string(&s);
            } else {
                if !evaluated.is_defined {
                    value = b.logical(value, LogicalOperator::Coalesce, b.string(""));
                }
                expressions.push(value);
                quasis.push(JavaScriptString::new());
            }
        }
        if expressions.is_empty() {
            let s = quasis.pop().expect("never empty");
            return (b.javascript_string(&s), has_state);
        }
        (b.javascript_template(&quasis, expressions), has_state)
    }

    pub(super) fn chunk_items(&self, parts: &[Part]) -> Vec<Item> {
        parts
            .iter()
            .map(|p| match p {
                Part::Text(s) => Item::Text {
                    data: Text::transformed(*s, self.source_text, decode_attribute),
                    raw: Text::Source(*s),
                },
                Part::Expression { expression, .. } => Item::Expression(*expression),
            })
            .collect()
    }
}
