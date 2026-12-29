use oxc_ast::ast::Statement;
use rsvelte_svelte_semantic::compiler_syntax_tree::Children;

use super::special::Hoisted;
use super::template::Template;
use super::{EMPTY_COMMENT, R, ServerCompilationContext};
use crate::lower::component::{Standalone, standalone};
use crate::render_plan::Region;

impl<'c, 'o> ServerCompilationContext<'c, 'o> {
    pub(super) fn fragment(&mut self, children: Children) -> R<Vec<Statement<'o>>> {
        self.fragment_without(children, |_| false)
    }

    /// Upstream `Fragment` over the children but the snippets named so that `skipped` holds,
    /// which the caller declares: the snippets come first (upstream `state.init`).
    pub(super) fn fragment_without(
        &mut self,
        children: Children,
        skipped: fn(&str) -> bool,
    ) -> R<Vec<Statement<'o>>> {
        let (mut snippets, template) = self.fragment_parts(children, skipped)?;
        snippets.extend(template);
        Ok(snippets)
    }

    /// The snippets a fragment declares, apart from the rest of it.
    pub(super) fn fragment_parts(
        &mut self,
        children: Children,
        skipped: fn(&str) -> bool,
    ) -> R<(Vec<Statement<'o>>, Vec<Statement<'o>>)> {
        let plan = self.plan;
        self.region_parts(plan.fragment(children), skipped)
    }

    /// [`Self::fragment_parts`] over a region the plan prepared, such as one slot's.
    pub(super) fn region_parts(
        &mut self,
        region: &Region,
        skipped: fn(&str) -> bool,
    ) -> R<(Vec<Statement<'o>>, Vec<Statement<'o>>)> {
        let mut template = None;
        let declarations = self.declaring(|sx| {
            template = Some(sx.fragment_template(region, skipped)?);
            Ok(Vec::new())
        })?;
        let template = template.expect("lowered above");
        Ok((declarations, template.finish()))
    }

    /// What `lower` returns, after what it declares: the snippets, the names, and the steps that
    /// assign those that wait.
    pub(super) fn declaring(
        &mut self,
        lower: impl FnOnce(&mut Self) -> R<Vec<Statement<'o>>>,
    ) -> R<Vec<Statement<'o>>> {
        let snippets = std::mem::take(&mut self.snippets);
        let steps = std::mem::take(&mut self.steps);
        let lowered = lower(self);
        let mut declared = std::mem::replace(&mut self.snippets, snippets);
        let mut steps = std::mem::replace(&mut self.steps, steps);
        let b = self.b;
        declared.extend(steps.take(b, &self.waits).map(|(name, steps)| {
            b.var(&name, b.call(b.member(b.id("$$renderer"), "run"), [steps]))
        }));
        declared.extend(lowered?);
        Ok(declared)
    }

    fn fragment_template(
        &mut self,
        cleaned: &Region,
        skipped: fn(&str) -> bool,
    ) -> R<Template<'c, 'o>> {
        let mut template = Template::new(self.b);
        self.hoisted_elements(
            &cleaned.hoisted,
            (Hoisted::BeforeChildren, skipped),
            &mut template,
        )?;
        if cleaned.text_first {
            template.text(EMPTY_COMMENT);
        }
        match standalone(
            self.compiler_syntax_tree,
            self.javascript,
            self.res,
            self.source_text,
            cleaned,
            self.development.hmr,
        ) {
            Some(Standalone::Render(tag)) => self.render_tag(tag, true, &mut template),
            Some(Standalone::Component(component)) => {
                self.component(component, true, &mut template)?;
            }
            None => self.process_children(&cleaned.items, &mut template)?,
        }
        self.hoisted_elements(
            &cleaned.hoisted,
            (Hoisted::AfterChildren, skipped),
            &mut template,
        )?;
        Ok(template)
    }
}
