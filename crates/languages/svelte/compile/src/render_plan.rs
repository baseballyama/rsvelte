//! Target independent render regions, fixed before JavaScript lowering.

use std::borrow::Cow;

use rsvelte_kernel::index::{IndexRange, IndexVector};
use rsvelte_kernel::newtype_index;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    AttributeIdentifier, AttributeValue, Children, CompilerNodeIdentifier, CompilerSyntaxTree,
    ElementKind, MetadataTag, NodeKind,
};
use rsvelte_svelte_semantic::input::ComponentInput;
use rsvelte_svelte_semantic::resolve::Resolution;
use rsvelte_typescript_tree::ExpressionIdentifier;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::input::CompileInput;

mod namespace;
mod normalize;
pub use namespace::{Namespace, Namespaces};
pub(crate) use normalize::is_template_whitespace;
pub use normalize::{Cleaned, Item, Parent, Text, clean_nodes, template_end};

newtype_index!(
    struct RegionIdentifier;
);

#[derive(Debug)]
pub struct Region {
    /// The nodes with no place in the markup, a development build's `{$inspect(…)}` tags last.
    pub hoisted: Box<[CompilerNodeIdentifier]>,
    pub items: Box<[Item]>,
    pub text_first: bool,
    /// Whether a lone component or render tag may mount at the block's own anchor.
    pub shares_anchor: bool,
    /// Upstream's inferred fragment namespace, which picks the template function.
    pub namespace: Namespace,
}

/// What the regions are planned from.
#[derive(Clone, Copy)]
struct Source<'a> {
    input: &'a CompileInput<'a>,
    res: &'a Resolution,
    dev: bool,
}

impl Source<'_> {
    fn is_inspection(self, node: CompilerNodeIdentifier) -> bool {
        let ComponentInput {
            compiler_syntax_tree,
            javascript,
            ..
        } = self.input.component;
        matches!(compiler_syntax_tree.node(node).kind, NodeKind::Expression { expression }
            if self.res.is_inspection(javascript.get_expression(expression)))
    }
}

/// Each slot's name and region.
type Slots = Box<[(Box<str>, RegionIdentifier)]>;

#[derive(Debug)]
pub struct RenderPlan {
    namespaces: Namespaces,
    regions: IndexVector<RegionIdentifier, Region>,
    source_regions: FxHashMap<Children, RegionIdentifier>,
    /// The slots of each component that has a child with a `slot` name.
    slots: FxHashMap<CompilerNodeIdentifier, Slots>,
    /// The `{expression}` tags inside an element whose content is bound, which upstream's
    /// `bound_contenteditable` writes once instead of in the render effect.
    editable: FxHashSet<ExpressionIdentifier>,
    /// The `{$inspect(…)}` tags the build drops, by where each starts.
    dropped: Vec<Span>,
    /// [`template_end`] of the document.
    template_end: u32,
}

impl RenderPlan {
    #[must_use]
    pub fn build(input: &CompileInput<'_>, res: &Resolution, dev: bool) -> Self {
        let mut plan = Self {
            namespaces: Namespaces::build(input),
            regions: IndexVector::new(),
            source_regions: FxHashMap::default(),
            slots: FxHashMap::default(),
            editable: bound_editable_tags(input),
            dropped: Vec::new(),
            template_end: template_end(input.component.source_text),
        };
        plan.region(
            Source { input, res, dev },
            input.component.compiler_syntax_tree.root,
            Parent::Root,
            preserves_whitespace(input),
        );
        plan.dropped.sort_unstable_by_key(|tag| tag.start_offset);
        plan
    }

    #[must_use]
    pub(crate) fn namespace(&self, node: CompilerNodeIdentifier) -> Namespace {
        self.namespaces.get(node)
    }

    /// Upstream `metadata.svg` and `metadata.mathml` of the element `node`.
    #[must_use]
    pub(crate) fn named(&self, node: CompilerNodeIdentifier) -> Namespace {
        self.namespaces.named(node)
    }

    /// Whether the `{expression}` tag stands inside an element whose content is bound.
    #[must_use]
    pub(crate) fn in_bound_editable(&self, expression: ExpressionIdentifier) -> bool {
        self.editable.contains(&expression)
    }

    /// Whether `offset` is in an `{$inspect(…)}` tag the build drops.
    #[must_use]
    pub(crate) fn is_dropped(&self, offset: u32) -> bool {
        let next = (self.dropped).partition_point(|tag| tag.start_offset <= offset);
        self.dropped[..next]
            .last()
            .is_some_and(|tag| offset < tag.end_offset)
    }

    /// # Panics
    /// If the plan has no region for this child-list key.
    #[must_use]
    pub fn fragment(&self, children: Children) -> &Region {
        let identifier = self
            .source_regions
            .get(&children)
            .expect("every render region was prepared");
        &self.regions[*identifier]
    }

    /// The regions of a component's slots, in upstream's order: all its `children` as `default`
    /// unless a child names its slot.
    pub(crate) fn slots(
        &self,
        component: CompilerNodeIdentifier,
        children: Children,
    ) -> impl Iterator<Item = (&str, &Region)> {
        let slots = self.slots.get(&component);
        let default = slots
            .is_none()
            .then(|| ("default", self.fragment(children)));
        let named = slots.into_iter().flatten();
        named
            .map(|(name, identifier)| (&**name, &self.regions[*identifier]))
            .chain(default)
    }

    fn region(
        &mut self,
        source: Source<'_>,
        children: Children,
        parent: Parent<'_>,
        preserve: bool,
    ) {
        // Empty child lists can share an offset; they all normalize to the same empty region.
        if self.source_regions.contains_key(&children) {
            return;
        }
        let nodes = source
            .input
            .component
            .compiler_syntax_tree
            .children(children);
        let identifier = self.nodes_region(source, nodes, parent, preserve);
        self.source_regions.insert(children, identifier);
    }

    fn component_regions(
        &mut self,
        source: Source<'_>,
        component: CompilerNodeIdentifier,
        children: Children,
        preserve: bool,
    ) {
        self.region(source, children, Parent::Component, preserve);
        let ComponentInput {
            compiler_syntax_tree: tree,
            source_text,
            ..
        } = source.input.component;
        let Some(groups) = slot_groups(tree, source_text, tree.children(children)) else {
            return;
        };
        let slots = groups
            .into_iter()
            .map(|(name, nodes)| {
                let region = self.nodes_region(source, &nodes, Parent::Component, preserve);
                (name.into(), region)
            })
            .collect();
        self.slots.insert(component, slots);
    }

    fn nodes_region(
        &mut self,
        source: Source<'_>,
        nodes: &[CompilerNodeIdentifier],
        parent: Parent<'_>,
        preserve: bool,
    ) -> RegionIdentifier {
        let ComponentInput {
            compiler_syntax_tree: tree,
            source_text,
            ..
        } = source.input.component;
        let (namespace, drops_whitespace) = self.namespaces.fragment(tree, source_text, nodes);
        let inspected = nodes.iter().any(|&node| source.is_inspection(node));
        let (inspections, rendered) = if inspected {
            let (inspections, rendered): (Vec<_>, Vec<_>) =
                nodes.iter().partition(|&&node| source.is_inspection(node));
            (inspections, Cow::Owned(rendered))
        } else {
            (Vec::new(), Cow::Borrowed(nodes))
        };
        let mut cleaned = clean_nodes(
            tree,
            source_text,
            parent,
            &rendered,
            preserve,
            drops_whitespace,
            self.template_end,
        );
        if source.dev {
            cleaned.hoisted.extend(inspections);
        } else {
            self.dropped
                .extend(inspections.iter().map(|&node| tree.node(node).span));
        }
        let is_fallback = matches!(parent, Parent::EachFallback);
        if is_fallback && cleaned.items.is_empty() && !cleaned.hoisted.is_empty() {
            cleaned.items.push(Item::Comment);
        }
        let region = Region {
            hoisted: cleaned.hoisted.into_boxed_slice(),
            items: cleaned.items.into_boxed_slice(),
            text_first: cleaned.text_first,
            shares_anchor: !is_fallback,
            namespace,
        };
        let identifier = self.regions.push(region);
        for &node in nodes {
            match &tree.node(node).kind {
                NodeKind::Element(element) if element.kind.renders_component() => {
                    self.component_regions(source, node, element.children, preserve);
                }
                NodeKind::Element(element) => {
                    let tag = element.name.text(source_text);
                    let tag = if tag.bytes().any(|byte| byte.is_ascii_uppercase()) {
                        Cow::Owned(tag.to_ascii_lowercase())
                    } else {
                        Cow::Borrowed(tag)
                    };
                    self.region(
                        source,
                        element.children,
                        Parent::Element(&tag),
                        preserve
                            || matches!(tag.as_ref(), "pre" | "textarea" | "script")
                            || element.kind == ElementKind::Title,
                    );
                }
                NodeKind::If {
                    branches,
                    otherwise,
                } => {
                    for branch in tree.branches(*branches) {
                        self.region(source, branch.body, Parent::Block, preserve);
                    }
                    if let Some(otherwise) = otherwise {
                        self.region(source, *otherwise, Parent::Block, preserve);
                    }
                }
                NodeKind::Each(each) => {
                    self.region(source, each.body, Parent::Each, preserve);
                    if let Some(fallback) = each.fallback {
                        self.region(source, fallback, Parent::EachFallback, preserve);
                    }
                }
                NodeKind::Key { .. } | NodeKind::Await(_) => {
                    for c in tree.child_lists(node) {
                        self.region(source, c, Parent::Block, preserve);
                    }
                }
                NodeKind::Snippet(snippet) => {
                    self.region(source, snippet.body, Parent::Snippet, preserve);
                }
                NodeKind::Text { .. }
                | NodeKind::Comment { .. }
                | NodeKind::Expression { .. }
                | NodeKind::Render { .. }
                | NodeKind::Html { .. }
                | NodeKind::Const { .. }
                | NodeKind::Debug { .. }
                | NodeKind::Declaration { .. } => {}
            }
        }
        identifier
    }
}

/// Upstream's `bound_contenteditable`: the tags below a regular element that binds its content
/// and is `contenteditable` or `contenteditable="true"`, through every nested fragment.
fn bound_editable_tags(input: &CompileInput<'_>) -> FxHashSet<ExpressionIdentifier> {
    let tree = input.component.compiler_syntax_tree;
    let source_text = input.component.source_text;
    let bound = |identifier: CompilerNodeIdentifier| {
        let NodeKind::Element(element) = &tree.node(identifier).kind else {
            return false;
        };
        let attributes = tree.attributes(element.attributes);
        let named = |a: &&rsvelte_svelte_semantic::compiler_syntax_tree::Attribute, name: &str| {
            a.name.text(source_text) == name
        };
        element.kind == ElementKind::Regular
            && attributes.iter().any(|a| {
                matches!(a.value, AttributeValue::Bind(_))
                    && ["innerHTML", "innerText", "textContent"]
                        .iter()
                        .any(|name| named(&a, name))
            })
            && attributes.iter().any(|a| {
                named(&a, "contenteditable")
                    && match &a.value {
                        AttributeValue::Boolean => true,
                        AttributeValue::Static(value) => &**value == "true",
                        _ => false,
                    }
            })
    };
    let mut tags = FxHashSet::default();
    for (identifier, _) in tree.elements() {
        if !bound(identifier) {
            continue;
        }
        // A bound element inside another is already covered by the outer one's walk.
        let mut ancestor = tree.node(identifier).parent;
        let nested = std::iter::from_fn(|| {
            let current = ancestor?;
            ancestor = tree.node(current).parent;
            Some(current)
        })
        .any(bound);
        if !nested {
            collect_tags(tree, identifier, &mut tags);
        }
    }
    tags
}

fn collect_tags(
    tree: &CompilerSyntaxTree,
    node: CompilerNodeIdentifier,
    tags: &mut FxHashSet<ExpressionIdentifier>,
) {
    for children in tree.child_lists(node) {
        for &child in tree.children(children) {
            if let NodeKind::Expression { expression } = tree.node(child).kind {
                tags.insert(expression);
            }
            collect_tags(tree, child, tags);
        }
    }
}

/// The `preserveWhitespace` option, or `<svelte:options preserveWhitespace>` set to true.
fn preserves_whitespace(input: &CompileInput<'_>) -> bool {
    let component = &input.component;
    let (tree, javascript) = (&component.compiler_syntax_tree, &component.javascript);
    input.preserve_whitespace
        || tree.elements().any(|(_, element)| {
            element.kind == ElementKind::Metadata(Some(MetadataTag::Options))
                && tree.attributes(element.attributes).iter().any(|attribute| {
                    attribute.name.text(component.source_text) == "preserveWhitespace"
                        && match attribute.value {
                            AttributeValue::Boolean => true,
                            AttributeValue::Expression { expression, .. }
                            | AttributeValue::Shorthand(expression) => matches!(
                                javascript.get_expression(expression).get_inner_expression(),
                                oxc_ast::ast::Expression::BooleanLiteral(literal) if literal.value
                            ),
                            _ => false,
                        }
                })
        })
}

/// A component's children but its snippets, grouped by the slot they fill (upstream
/// `determine_slot`), in the order upstream's object lists the names; `None` when every child
/// fills the default slot.
fn slot_groups<'t>(
    tree: &'t CompilerSyntaxTree,
    source: &str,
    nodes: &[CompilerNodeIdentifier],
) -> Option<Vec<(&'t str, Vec<CompilerNodeIdentifier>)>> {
    let slot = |node| match &tree.node(node).kind {
        NodeKind::Snippet(_) => None,
        NodeKind::Element(element) => Some(slot_name(tree, source, element.attributes)),
        _ => Some(None),
    };
    nodes.iter().find_map(|&node| slot(node).flatten())?;
    let mut groups: Vec<(&str, Vec<CompilerNodeIdentifier>)> = Vec::new();
    for &node in nodes {
        let Some(name) = slot(node) else { continue };
        let name = name.unwrap_or("default");
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, group)) => group.push(node),
            None => groups.push((name, vec![node])),
        }
    }
    // Object keys that are array indices come first, in numeric order.
    groups.sort_by_key(|&(name, _)| array_index(name).map_or((1, 0), |index| (0, index)));
    Some(groups)
}

fn array_index(name: &str) -> Option<u32> {
    let index = name.parse::<u32>().ok().filter(|&i| i != u32::MAX)?;
    (index.to_string() == name).then_some(index)
}

/// The name a static `slot` attribute gives (upstream `determine_slot`).
pub(crate) fn slot_name<'t>(
    tree: &'t CompilerSyntaxTree,
    source: &str,
    attributes: IndexRange<AttributeIdentifier>,
) -> Option<&'t str> {
    if !tree.has_static_slot(attributes) {
        return None;
    }
    tree.attributes(attributes)
        .iter()
        .find_map(|a| match &a.value {
            AttributeValue::Static(name) if a.name.text(source) == "slot" => Some(&**name),
            _ => None,
        })
}
