use rsvelte_svelte_semantic::compiler_syntax_tree::{CompilerNodeIdentifier, NodeKind};

use super::{ClientCompilationContext, Frag, Lists, NodeVar};
use crate::lower::builder::Runtime;
use crate::render_plan::Namespace;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `HtmlTag` (client); `controlled` when it is its element's only child, which is
    /// then `node`.
    pub(super) fn markup_tag(
        &self,
        identifier: CompilerNodeIdentifier,
        node: &NodeVar,
        controlled: bool,
        frag: &mut Frag<'o>,
        l: &mut Lists<'o>,
    ) {
        let b = self.b;
        if !controlled {
            frag.tpl.push_comment();
        }
        let NodeKind::Html { expression } = self.compiler_syntax_tree.node(identifier).kind else {
            unreachable!("an html tag")
        };
        let markup = b.thunk(self.expression(expression));
        // A controlled tag's element gives the namespace.
        let namespace = (!controlled).then(|| self.plan.namespace(identifier));
        let set = |on: bool| on.then(|| b.boolean(true));
        let arguments = vec![
            Some(node.id(b)),
            Some(markup),
            set(controlled),
            set(namespace == Some(Namespace::Svg)),
            set(namespace == Some(Namespace::Mathml)),
            set((self.tracker).ignored(
                self.compiler_syntax_tree.node(identifier).span,
                "hydration_html_changed",
            )),
            self.location(
                self.compiler_syntax_tree.node(identifier).span.start_offset,
                true,
            ),
        ];
        l.initializer
            .push(b.statement(b.runtime_some("html", arguments)));
    }
}
