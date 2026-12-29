use oxc_ast::ast::Statement;
use rsvelte_svelte_semantic::compiler_syntax_tree::NodeKind;
use rsvelte_svelte_syntax::syntax_tree::escape_markup;
use rsvelte_typescript_tree::{ExpressionIdentifier, JavaScriptString};

use super::promises::Child;
use super::template::Template;
use super::{R, ServerCompilationContext};
use crate::lower::async_arrow::{Body, async_arrow};
use crate::lower::builder::Runtime;
use crate::lower::suspension::Suspension;
use crate::render_plan::Item;

impl<'o> ServerCompilationContext<'_, 'o> {
    /// Upstream `process_children` (server).
    pub(super) fn process_children(
        &mut self,
        items: &[Item],
        template: &mut Template<'_, 'o>,
    ) -> R<()> {
        let mut sequence: Vec<&Item> = Vec::new();
        for item in items {
            match item {
                &Item::Expression(e)
                    if let suspension = self.suspension(e)
                        && suspension.is_async() =>
                {
                    self.flush(&mut sequence, template);
                    template.statement(self.awaited_text(e, &suspension));
                }
                Item::Text { .. } | Item::Expression(_) => sequence.push(item),
                Item::Comment => {
                    self.flush(&mut sequence, template);
                    template.text("<!---->");
                }
                Item::Node(identifier) => {
                    self.flush(&mut sequence, template);
                    match self.compiler_syntax_tree.node(*identifier).kind {
                        NodeKind::Element(_) => self.element(*identifier, template)?,
                        NodeKind::If { .. } => self.if_block(*identifier, template)?,
                        NodeKind::Each(_) => self.each_block(*identifier, template)?,
                        NodeKind::Key { .. } => self.key_block(*identifier, template)?,
                        NodeKind::Await(_) => self.await_block(*identifier, template)?,
                        // Upstream `HtmlTag` (server).
                        NodeKind::Html { expression } => self.markup_tag(expression, template),
                        NodeKind::Render { .. } => self.render_tag(*identifier, false, template),
                        _ => unreachable!("clean_nodes keeps only elements and blocks as nodes"),
                    }
                }
            }
        }
        self.flush(&mut sequence, template);
        Ok(())
    }

    /// Upstream `HtmlTag` (server).
    fn markup_tag(&self, e: ExpressionIdentifier, template: &mut Template<'_, 'o>) {
        let b = self.b;
        let markup = b.runtime("html", [self.expression(e)]);
        let suspension = self.suspension(e);
        if suspension.is_async() {
            let push = b.call(b.member(b.id("$$renderer"), "push"), [markup]);
            let push = [b.statement(push)];
            template.statements(self.suspended(&suspension, Child::Block, push));
        } else {
            template.expression(markup);
        }
    }

    /// `$$renderer.push(async () => $.escape(await e))`: the renderer resolves the text itself.
    fn awaited_text(&self, e: ExpressionIdentifier, suspension: &Suspension) -> Statement<'o> {
        let b = self.b;
        let text = b.runtime("escape", [self.expression(e)]);
        let text = if suspension.awaits {
            async_arrow(b, b.parameters([]), Body::Expression(text))
        } else {
            b.thunk(text)
        };
        let push = b.call(b.member(b.id("$$renderer"), "push"), [text]);
        if suspension.blockers.is_empty() {
            return b.statement(push);
        }
        let render = b.arrow(b.parameters(["$$renderer"]), push);
        self.child(&suspension.blockers, Child::Inline, render)
    }

    fn flush(&self, sequence: &mut Vec<&Item>, template: &mut Template<'_, 'o>) {
        if sequence.is_empty() {
            return;
        }
        let mut quasis = vec![JavaScriptString::new()];
        let mut expressions = Vec::new();
        for item in sequence.drain(..) {
            match item {
                Item::Text { data, .. } => {
                    quasis
                        .last_mut()
                        .expect("never empty")
                        .push_str(&escape_markup(
                            data.get(self.source_text, self.compiler_syntax_tree),
                            false,
                        ));
                }
                Item::Expression(e) => {
                    let evaluated = self.evaluate(*e);
                    if evaluated.is_known {
                        let s = evaluated.value.to_template_string();
                        quasis
                            .last_mut()
                            .expect("never empty")
                            .push_string_mapped(&s, |text| escape_markup(text, false));
                    } else {
                        expressions.push(self.b.runtime("escape", [self.expression(*e)]));
                        quasis.push(JavaScriptString::new());
                    }
                }
                Item::Node(_) | Item::Comment => {
                    unreachable!("sequences hold text and expressions")
                }
            }
        }
        template.quasis(quasis, expressions);
    }
}
