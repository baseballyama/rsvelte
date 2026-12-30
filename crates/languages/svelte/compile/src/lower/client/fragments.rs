use oxc_allocator::{CloneIn, GetAllocator};
use oxc_ast::ast::{Expression, Statement};
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Children, CompilerNodeIdentifier, ElementKind, MetadataTag, NodeKind,
};

use super::memo::{Effect, effect_arguments};
use super::template::Template;
use super::{ClientCompilationContext, Frag, Lists, NodeVar, Prev, R};
use crate::lower::builder::Runtime;
use crate::lower::component::Standalone;
use crate::lower::unsupported;
use crate::render_plan::{Item, Namespace, Region};

pub(super) const TEMPLATE_FRAGMENT: u32 = 1;
const TEMPLATE_USE_SVG: u32 = 1 << 2;
const TEMPLATE_USE_MATHML: u32 = 1 << 3;

impl<'o> ClientCompilationContext<'_, 'o> {
    /// Upstream `Fragment` visitor: the statements of one block.
    pub(super) fn fragment(&mut self, children: Children) -> R<Vec<Statement<'o>>> {
        self.fragment_without(children, |_, _| false)
    }

    /// Upstream `Fragment` over the children but the hoisted ones for which `skipped` holds,
    /// which the caller lowers itself: the snippets come first (upstream `state.snippets`).
    pub(super) fn fragment_without(
        &mut self,
        children: Children,
        skipped: impl Fn(&Self, &NodeKind) -> bool,
    ) -> R<Vec<Statement<'o>>> {
        let plan = self.plan;
        self.region_without(plan.fragment(children), skipped)
    }

    /// [`Self::fragment_without`] over a region the plan prepared, such as one slot's.
    pub(super) fn region_without(
        &mut self,
        region: &Region,
        skipped: impl Fn(&Self, &NodeKind) -> bool,
    ) -> R<Vec<Statement<'o>>> {
        let (mut snippets, body) =
            self.collecting_snippets(|context| context.fragment_body(region, skipped));
        snippets.extend(body?);
        Ok(snippets)
    }

    /// `f`'s result and the snippets it declares (upstream `state.snippets`), kept apart.
    pub(super) fn collecting_snippets<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T,
    ) -> (Vec<Statement<'o>>, T) {
        let outer = std::mem::take(&mut self.snippets);
        let result = f(self);
        (std::mem::replace(&mut self.snippets, outer), result)
    }

    fn fragment_body(
        &mut self,
        cleaned: &Region,
        skipped: impl Fn(&Self, &NodeKind) -> bool,
    ) -> R<Vec<Statement<'o>>> {
        let b = self.b;
        let items = &cleaned.items;
        let mut frag = Frag::default();
        let mut l = Lists::default();
        self.fragment_hoisted(&cleaned.hoisted, &skipped, &mut frag, &mut l)?;
        if items.is_empty() {
            self.run_steps(&mut l);
            l.lets.append(&mut l.consts);
            l.lets.append(&mut l.initializer);
            l.lets.append(&mut l.after);
            return Ok(l.lets);
        }
        let lone_fragment = self.lone_fragment(items)?;
        let mut hydrate_locations = None;
        let root = if let Some(identifier) = lone_fragment {
            self.special_element(identifier, &NodeVar::bare(""), &mut frag, &mut l)?;
            None
        } else if let Some((el, name)) = self.single_element(items) {
            let (name, location) = self.element_name(name);
            let identifier = NodeVar::new(self.names.generate(name), location);
            self.element(el, &identifier, &mut frag, &mut l)?;
            let callee = self.transform_template(&frag.tpl, cleaned.namespace, "root", 0);
            hydrate_locations = self.hydrate_locations(&frag.tpl, &callee, &identifier);
            Some((identifier, b.call(callee, [])))
        } else if let [Item::Text { data, .. }] = items.as_ref() {
            let identifier = NodeVar::bare(self.names.generate("text"));
            let data = b.string(data.get(self.source_text, self.compiler_syntax_tree));
            Some((identifier, b.runtime("text", [data])))
        } else {
            let identifier = NodeVar::bare(self.names.generate("fragment"));
            let use_space_template = items.iter().any(|i| matches!(i, Item::Expression(_)))
                && items
                    .iter()
                    .all(|i| matches!(i, Item::Text { .. } | Item::Expression(_)));
            if use_space_template {
                let text = NodeVar::bare(self.names.generate("text"));
                let initial = Prev::Identifier(text.clone());
                self.process_children(items, initial, false, &mut frag, &mut l)?;
                Some((text, b.runtime("text", [])))
            } else if let Some(standalone) = crate::lower::component::standalone(
                self.compiler_syntax_tree,
                self.javascript,
                self.res,
                self.source_text,
                cleaned,
                self.development.hmr,
            ) {
                // A lone static component or render tag has no markup to clone, so it mounts at
                // the anchor.
                let anchor = NodeVar::bare("$$anchor");
                match standalone {
                    Standalone::Render(tag) => {
                        self.render_tag(tag, &anchor, true, &mut frag, &mut l);
                    }
                    Standalone::Component(component) => {
                        self.component(component, &anchor, true, &mut frag, &mut l)?;
                    }
                }
                None
            } else {
                let initial = Prev::Call {
                    method: "first_child",
                    of: identifier.clone(),
                    content: false,
                };
                self.process_children(items, initial, false, &mut frag, &mut l)?;
                let callee = self.transform_template(
                    &frag.tpl,
                    cleaned.namespace,
                    "root",
                    TEMPLATE_FRAGMENT,
                );
                hydrate_locations = self.hydrate_locations(&frag.tpl, &callee, &identifier);
                Some((identifier, b.call(callee, [])))
            }
        };
        let close = root.map(|(identifier, call)| {
            l.initializer.insert(0, identifier.declare(b, call));
            self.append(&identifier)
        });

        self.run_steps(&mut l);
        let mut body = std::mem::take(&mut l.lets);
        body.append(&mut l.consts);
        if cleaned.text_first {
            body.push(b.statement(b.runtime("next", [])));
        }
        body.append(&mut l.initializer);
        if !l.update.is_empty() {
            let effect = self.render_statement(&mut frag, std::mem::take(&mut l.update));
            body.push(effect);
        }
        body.append(&mut l.after);
        body.extend(hydrate_locations);
        body.extend(close);
        Ok(body)
    }

    /// `var promises = $.run([…])`, after the names its steps assign.
    pub(super) fn run_steps(&self, l: &mut Lists<'o>) {
        let b = self.b;
        if let Some((name, steps)) = l.steps.take(b, &self.waits) {
            l.consts.push(b.var(&name, b.runtime("run", [steps])));
        }
    }

    /// The fragment's only node, when it is a regular element, with its name.
    fn single_element(&self, items: &[Item]) -> Option<(CompilerNodeIdentifier, Span)> {
        match items {
            [Item::Node(identifier)] => match &self.compiler_syntax_tree.node(*identifier).kind {
                NodeKind::Element(e) if e.kind == ElementKind::Regular => {
                    Some((*identifier, e.name))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Upstream's `is_single_child_not_needing_template` for a `<svelte:fragment>`, which renders
    /// at the fragment's anchor; one beside other content is refused.
    fn lone_fragment(&self, items: &[Item]) -> R<Option<CompilerNodeIdentifier>> {
        let tree = self.compiler_syntax_tree;
        let mut fragments = items.iter().filter_map(|item| match item {
            Item::Node(identifier) => match &tree.node(*identifier).kind {
                NodeKind::Element(e)
                    if e.kind == ElementKind::Metadata(Some(MetadataTag::Fragment)) =>
                {
                    Some(*identifier)
                }
                _ => None,
            },
            _ => None,
        });
        match fragments.next() {
            Some(identifier) if items.len() == 1 => Ok(Some(identifier)),
            Some(identifier) => unsupported(
                "a `<svelte:fragment>` beside other content",
                tree.node(identifier).span,
            ),
            None => Ok(None),
        }
    }

    fn fragment_hoisted(
        &mut self,
        identifiers: &[CompilerNodeIdentifier],
        skipped: &impl Fn(&Self, &NodeKind) -> bool,
        frag: &mut Frag<'o>,
        lists: &mut Lists<'o>,
    ) -> R<()> {
        for &identifier in identifiers {
            if skipped(self, &self.compiler_syntax_tree.node(identifier).kind) {
                continue;
            }
            self.hoisted_element(identifier, frag, lists)?;
        }
        Ok(())
    }

    /// Upstream `build_hydration_locations_statement`: once hydrated, a development build
    /// gives the template's elements their source locations.
    pub(super) fn hydrate_locations(
        &self,
        tpl: &Template,
        template: &Expression<'o>,
        node: &NodeVar,
    ) -> Option<Statement<'o>> {
        let b = self.b;
        (self.development.dev && tpl.has_root_element()).then(|| {
            let template = template.clone_in(b.allocator());
            let call = b.call(b.member(template, "hydrate_assign_locations"), [node.id(b)]);
            b.statement(call)
        })
    }

    pub(super) fn append(&self, node: &NodeVar) -> Statement<'o> {
        let b = self.b;
        b.statement(b.runtime("append", [b.id("$$anchor"), node.id(b)]))
    }

    /// Upstream `build_render_statement`.
    pub(super) fn render_statement(
        &self,
        frag: &mut Frag<'o>,
        mut update: Vec<Statement<'o>>,
    ) -> Statement<'o> {
        let b = self.b;
        let Effect { parameters, values } =
            std::mem::take(&mut frag.memo).into_effect(self, &mut update);
        let callback = match update.as_mut_slice() {
            [Statement::ExpressionStatement(s)] => {
                let e = std::mem::replace(&mut s.expression, b.null());
                b.arrow(parameters, e)
            }
            _ => b.arrow_block(parameters, update, false),
        };
        b.statement(b.runtime_some("template_effect", effect_arguments(callback, values)))
    }

    /// Upstream `transform_template`: hoists `var root = $.from_html(…)` (shared by identical
    /// templates) and returns the callee that builds the fragment.
    pub(super) fn transform_template(
        &mut self,
        tpl: &Template,
        namespace: Namespace,
        name: &str,
        flags: u32,
    ) -> Expression<'o> {
        let b = self.b;
        if tpl.is_lone_comment() {
            return b.member(b.id("$"), "comment");
        }
        if self.has_custom_renderer() {
            return self.tree_template(tpl, namespace, name, flags);
        }
        let markup = tpl.markup();
        let key = (namespace, flags, markup);
        // A development build locates each template's elements, so no two share one.
        let dev = self.development.dev;
        if let Some(existing) = self.templates.get(&key).filter(|_| !dev) {
            return b.id(existing);
        }
        let t = b.template([key.2.as_str()], []);
        let flags_arg = (flags != 0).then(|| b.number(f64::from(flags)));
        let call = b.runtime_some(
            match namespace {
                Namespace::Html => "from_html",
                Namespace::Svg => "from_svg",
                Namespace::Mathml => "from_mathml",
            },
            vec![Some(t), flags_arg],
        );
        let call = if tpl.contains_script {
            b.runtime("with_script", [call])
        } else {
            call
        };
        let call = self.located(tpl, call);
        let identifier = self.names.unique(name);
        self.hoisted.push(b.var(&identifier, call));
        let read = b.id(&identifier);
        self.templates.insert(key, identifier);
        read
    }

    /// Upstream's template for a custom renderer, which has no `<template>` to parse one: a tree
    /// it creates the nodes from, each template its own.
    fn tree_template(
        &mut self,
        tpl: &Template,
        namespace: Namespace,
        name: &str,
        flags: u32,
    ) -> Expression<'o> {
        let b = self.b;
        let flags = flags
            | match namespace {
                Namespace::Html => 0,
                Namespace::Svg => TEMPLATE_USE_SVG,
                Namespace::Mathml => TEMPLATE_USE_MATHML,
            };
        let flags = (flags != 0).then(|| b.number(f64::from(flags)));
        let call = b.runtime_some("from_tree", vec![Some(tpl.tree(b)), flags]);
        let call = self.located(tpl, call);
        let identifier = self.names.unique(name);
        self.hoisted.push(b.var(&identifier, call));
        b.id(&identifier)
    }

    /// A development build locates the elements of the template that `call` makes.
    fn located(&self, tpl: &Template, call: Expression<'o>) -> Expression<'o> {
        if !self.development.dev || !tpl.has_root_element() {
            return call;
        }
        let b = self.b;
        let locations = tpl.locations(b, &|offset| self.locate(offset));
        let file = crate::lower::dev::file_of(b, &self.component_name);
        b.runtime("add_locations", [call, file, locations])
    }
}
