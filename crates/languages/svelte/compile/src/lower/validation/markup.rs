//! The template errors upstream's parser and analysis raise, one walk for elements and
//! components.

use oxc_ast::ast::Expression;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    Attribute, Each, EachKey, ElementKind, MetadataTag, Modifiers,
};
use rsvelte_typescript_tree::{ExpressionIdentifier, Tree, document_span};
use rustc_hash::FxHashSet;

mod attributes;
mod handlers;
mod lets;
mod slot_snippets;
mod slots;

pub(in crate::lower) use handlers::mixed_syntaxes;
use rsvelte_kernel::diagnostics::Diagnostic;
use rsvelte_svelte_semantic::compiler_syntax_tree::{
    AttributeValue, Children, CompilerNodeIdentifier, Element, NodeKind,
};
use rsvelte_svelte_semantic::markup_tree::{Ancestors, invalid_with_parent};
use rsvelte_svelte_semantic::resolve::Resolution;
use rsvelte_svelte_semantic::typescript::without_typescript;
use rsvelte_svelte_semantic::warnings::slot_name_error;
pub(in crate::lower) use slot_snippets::slot_snippet_conflict;

use crate::input::CompileInput;
use crate::lower::async_arrow::{accessor_awaits, awaits, pattern_awaits};
use crate::lower::attributes::is_directive;
use crate::lower::invalid;
use crate::render_plan::is_template_whitespace;

/// The nearest component, `<svelte:element>` or custom element above a node, which decides where a
/// `slot` attribute may go.
#[derive(Clone, Copy)]
enum Owner {
    Component(CompilerNodeIdentifier),
    Element,
}

/// Upstream's `parent_element` and what its `RegularElement` visitor reads from the path above.
#[derive(Clone, Copy, Default)]
struct Placement<'a> {
    /// The nearest regular element, unless a component or snippet is nearer.
    parent: Option<&'a str>,
    depth: u32,
    /// A block lies between the node and `parent`.
    crossed_block: bool,
    ancestors: Ancestors,
}

/// # Errors
///
/// `svelte_fragment_invalid_placement`, `slot_attribute_invalid_placement`,
/// `node_invalid_placement` or `bind_invalid_expression`, at the first node in document order
/// that has one, with where upstream's walk raises it: an element's own checks where the walk
/// enters it, before its directives' expressions.
pub(in crate::lower) fn check(
    input: &CompileInput<'_>,
    res: &Resolution,
) -> Result<(), (u32, Diagnostic)> {
    walk(
        input,
        res,
        input.component.compiler_syntax_tree.root,
        None,
        &Placement::default(),
    )
}

fn walk<'a>(
    input: &CompileInput<'a>,
    res: &Resolution,
    children: Children,
    owner: Option<Owner>,
    placement: &Placement<'a>,
) -> Result<(), (u32, Diagnostic)> {
    let tree = input.component.compiler_syntax_tree;
    let source = input.component.source_text;
    let mut slots = FxHashSet::default();
    for &identifier in tree.children(children) {
        let node = tree.node(identifier);
        let here = |e: Diagnostic| (node.span.start_offset, e);
        let text = match &node.kind {
            &NodeKind::Expression { expression } => {
                !res.is_inspection(input.component.javascript.get_expression(expression))
            }
            kind => kind
                .text(source)
                .is_some_and(|text| text.contains(|c| !is_template_whitespace(c))),
        };
        if text
            && let Some(parent) = placement.parent
            && let Some(message) = invalid_with_parent("#text", parent)
        {
            return node_invalid_placement(&message, node.span).map_err(here);
        }
        if tree.custom_renderer && matches!(node.kind, NodeKind::Html { .. }) {
            return super::incompatible_with_custom_renderer("`@html`", node.span).map_err(here);
        }
        let (inner, inner_placement) = match &node.kind {
            NodeKind::Element(el) => {
                let entered = element(input, identifier, el, owner, placement, &mut slots);
                let entered = entered.map_err(here)?;
                let attributes = tree.attributes(el.attributes);
                directives(input, el, attributes).map_err(|e| (e.span.start_offset, e))?;
                // Upstream meets a `let:` as it visits the attribute, after the element's own
                // checks.
                lets::placement(el, attributes).map_err(|e| (e.span.start_offset, e))?;
                lets::snippet_conflict(input, el, attributes).map_err(here)?;
                if input.experimental_async {
                    illegal_await(input.component.javascript, attributes)
                        .map_err(|e| (e.span.end_offset, e))?;
                }
                entered
            }
            kind if let Some(pattern) = awaiting_pattern(input.component.javascript, kind) => {
                return invalid(
                    "block_invalid_await",
                    "Cannot use `await` in a block binding pattern",
                    pattern,
                )
                .map_err(here);
            }
            NodeKind::Each(each) if let Some(rune) = each_rune(input, each) => {
                return super::state_invalid_placement(rune, node.span).map_err(here);
            }
            NodeKind::Each(each) if let Err(e) = each_key(input.component.javascript, each) => {
                return Err(here(e));
            }
            NodeKind::If { .. } | NodeKind::Each(_) | NodeKind::Await(_) | NodeKind::Key { .. } => {
                (
                    owner,
                    Placement {
                        crossed_block: true,
                        ancestors: placement.ancestors.cross_block(),
                        ..*placement
                    },
                )
            }
            NodeKind::Snippet(_) => (owner, Placement::default()),
            _ => (owner, *placement),
        };
        for children in tree.child_lists(identifier) {
            walk(input, res, children, inner, &inner_placement)?;
        }
    }
    Ok(())
}

/// How the block tells its items apart.
///
/// # Errors
///
/// Upstream's `each_key_without_as`.
pub(in crate::lower) fn each_key(javascript: &Tree, each: &Each) -> Result<EachKey, Diagnostic> {
    each.key(javascript).map_err(|key| {
        let key = without_typescript(javascript.get_expression(key));
        let key = oxc_span::GetSpan::span(key);
        crate::lower::error(
            "each_key_without_as",
            "An `{#each ...}` block without an `as` clause cannot have a key",
            document_span(key),
        )
    })
}

/// Upstream raises it once it has visited the directive's expressions.
fn illegal_await(javascript: &Tree, attributes: &[Attribute]) -> Result<(), Diagnostic> {
    let awaits = |e: ExpressionIdentifier| awaits(javascript.get_expression(e));
    let illegal = attributes.iter().find(|a| match a.value {
        AttributeValue::Use {
            action: function,
            argument,
        }
        | AttributeValue::Transition {
            function, argument, ..
        }
        | AttributeValue::Animate { function, argument } => {
            awaits(function) || argument.is_some_and(awaits)
        }
        AttributeValue::Attach(e) => awaits(e),
        AttributeValue::Bind(e) => match javascript.get_expression(e).get_inner_expression() {
            Expression::SequenceExpression(pair) => pair.expressions.iter().any(accessor_awaits),
            _ => awaits(e),
        },
        _ => false,
    });
    illegal.map_or(Ok(()), |attribute| {
        invalid(
            "illegal_await_expression",
            "`use:`, `transition:` and `animate:` directives, attachments and bindings do not \
                support await expressions",
            attribute.span,
        )
    })
}

/// Where a block's binding pattern that awaits stands.
fn awaiting_pattern(javascript: &Tree, kind: &NodeKind) -> Option<Span> {
    let patterns = match kind {
        NodeKind::Each(each) => [each.context, None],
        NodeKind::Await(block) => [block.value, block.error],
        _ => return None,
    };
    (patterns.into_iter().flatten())
        .map(|pattern| &javascript.get_pattern(pattern).pattern)
        .find(|pattern| pattern_awaits(pattern))
        .map(|pattern| document_span(oxc_span::GetSpan::span(pattern)))
}

/// Upstream's `EachBlock` refuses a context named `$state` or `$derived`.
fn each_rune<'a>(input: &CompileInput<'a>, each: &Each) -> Option<&'a str> {
    let context = input.component.javascript.get_pattern(each.context?);
    let oxc_ast::ast::BindingPattern::BindingIdentifier(name) = &context.pattern else {
        return None;
    };
    let name = name.name.as_str();
    matches!(name, "$state" | "$derived").then_some(name)
}

/// Upstream's `node_invalid_placement` for a regular element, and the placement of its children.
fn element_placement<'a>(
    input: &CompileInput<'a>,
    identifier: CompilerNodeIdentifier,
    el: &Element,
    placement: &Placement<'a>,
) -> Result<Placement<'a>, Diagnostic> {
    match el.kind {
        ElementKind::Regular => {}
        kind if kind.renders_component() => return Ok(Placement::default()),
        ElementKind::Metadata(Some(MetadataTag::Element | MetadataTag::Fragment)) => {
            return Ok(Placement::default());
        }
        _ => return Ok(*placement),
    }
    if input.component.compiler_syntax_tree.custom_renderer {
        return Ok(Placement::default());
    }
    let name = el.name.text(input.component.source_text);
    if let Some(parent) = placement.parent {
        // Past a block upstream only warns, and every later message is a warning too.
        let message = invalid_with_parent(name, parent).map_or_else(
            || placement.ancestors.invalid(name),
            |message| (!placement.crossed_block).then_some(message),
        );
        if let Some(message) = message {
            let span = input.component.compiler_syntax_tree.node(identifier).span;
            return node_invalid_placement(&message, span);
        }
    }
    Ok(Placement {
        parent: Some(name),
        depth: placement.depth + 1,
        crossed_block: false,
        ancestors: placement.parent.map_or(placement.ancestors, |parent| {
            (placement.ancestors).below((parent, placement.depth, placement.crossed_block), name)
        }),
    })
}

fn node_invalid_placement<T>(message: &str, span: Span) -> Result<T, Diagnostic> {
    invalid(
        "node_invalid_placement",
        format!(
            "{message}. The browser will 'repair' the HTML (by moving, removing, or inserting \
             elements) which breaks Svelte's assumptions about the structure of your components."
        ),
        span,
    )
}

/// The owner and placement are returned because the children are checked against them.
fn element<'a>(
    input: &CompileInput<'a>,
    identifier: CompilerNodeIdentifier,
    el: &'a Element,
    owner: Option<Owner>,
    placement: &Placement<'a>,
    slots: &mut FxHashSet<&'a str>,
) -> Result<(Option<Owner>, Placement<'a>), Diagnostic> {
    let tree = input.component.compiler_syntax_tree;
    let source = input.component.source_text;
    let node = tree.node(identifier);
    let attributes = tree.attributes(el.attributes);
    let parent = node.parent.map(|parent| &tree.node(parent).kind);
    // Upstream's `SvelteFragment` takes a component or `<svelte:component>`, not `<svelte:self>`.
    if el.kind == ElementKind::Metadata(Some(MetadataTag::Fragment))
        && !matches!(parent, Some(NodeKind::Element(p)) if matches!(p.kind, ElementKind::Component | ElementKind::Metadata(Some(MetadataTag::Component))))
    {
        return invalid(
            "svelte_fragment_invalid_placement",
            "`<svelte:fragment>` must be the direct child of a component",
            node.span,
        );
    }
    let start_tag = attributes::StartTag {
        input,
        el,
        node,
        parent,
        owner,
    };
    start_tag.check(slots)?;
    if el.kind == ElementKind::Slot {
        slot_attributes(attributes, source)?;
    }
    // The parser has moved content but one text into a `value` after the element's own.
    let values = (attributes.iter())
        .filter(|a| !is_directive(&a.value) && a.name.text(source) == "value")
        .count();
    if !tree.custom_renderer
        && el.kind == ElementKind::Regular
        && el.name.text(source) == "textarea"
        && values > usize::from(tree.children(el.children).is_empty())
    {
        return invalid(
            "textarea_invalid_content",
            "A `<textarea>` can have either a value attribute or (equivalently) child content, but \
                not both",
            node.span,
        );
    }
    let placement = element_placement(input, identifier, el, placement)?;
    let owner = match el.kind {
        kind if kind.renders_component() => Some(Owner::Component(identifier)),
        ElementKind::Metadata(Some(MetadataTag::Element)) => Some(Owner::Element),
        ElementKind::Regular if tree.is_custom_element(el, source) => Some(Owner::Element),
        _ => owner,
    };
    Ok((owner, placement))
}

/// Upstream's `SlotElement`: attributes, spreads and `let:` only, and a static `name` that is not
/// `default`.
fn slot_attributes(attributes: &[Attribute], source: &str) -> Result<(), Diagnostic> {
    for a in attributes {
        match &a.value {
            AttributeValue::Spread(_) | AttributeValue::Let(_) => {}
            value if is_directive(value) => {
                return invalid(
                    "slot_element_invalid_attribute",
                    "`<slot>` can only receive attributes and (optionally) let directives",
                    a.span,
                );
            }
            value if a.name.text(source) == "name" => {
                let name = match value {
                    AttributeValue::Static(text) => Some(&**text),
                    _ => None,
                };
                if let Some((code, message)) = slot_name_error(name) {
                    return invalid(code, message, a.span);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The directive that a custom renderer does not have, which `a` is.
fn dom_directive(a: &Attribute, source: &str, of_element: bool) -> Option<&'static str> {
    match a.value {
        AttributeValue::On { .. } => Some("`on:`"),
        AttributeValue::Animate { .. } => Some("`animate:`"),
        AttributeValue::Transition { intro, outro, .. } => Some(match (intro, outro) {
            (true, true) => "`transition:`",
            (true, false) => "`in:`",
            _ => "`out:`",
        }),
        AttributeValue::Bind(_) if of_element && a.name.text(source) != "this" => Some("`bind:`"),
        _ => None,
    }
}

/// The directives' own checks, which upstream makes after the element's.
fn directives(
    input: &CompileInput<'_>,
    el: &Element,
    attributes: &[Attribute],
) -> Result<(), Diagnostic> {
    let source = input.component.source_text;
    // Upstream's `BindDirective` reads `parent.name`, which is the tag as written.
    let host = match el.kind {
        ElementKind::Regular => Some(el.name.text(source)),
        ElementKind::Metadata(Some(MetadataTag::Element)) => Some("svelte:element"),
        _ => None,
    };
    for a in attributes {
        if input.component.compiler_syntax_tree.custom_renderer
            && let Some(directive) = dom_directive(a, source, host.is_some())
        {
            return super::incompatible_with_custom_renderer(directive, a.span);
        }
        if let (AttributeValue::Bind(_), Some(host)) = (&a.value, host) {
            crate::lower::bindings::check_binding(source, host, attributes, a)?;
        }
        if let AttributeValue::Style { modifiers, .. } = &a.value
            && ![Modifiers::default(), Modifiers::IMPORTANT].contains(modifiers)
        {
            return invalid(
                "style_directive_invalid_modifier",
                "`style:` directive can only use the `important` modifier",
                a.span,
            );
        }
        if let AttributeValue::Bind(target) = a.value
            && a.name.text(source) == "group"
            && matches!(
                input.component.javascript.get_expression(target),
                Expression::SequenceExpression(_)
            )
        {
            return invalid(
                "bind_group_invalid_expression",
                "`bind:group` can only bind to an Identifier or MemberExpression",
                a.span,
            );
        }
        if let AttributeValue::Bind(target) = a.value
            && let pair @ Expression::SequenceExpression(_) =
                input.component.javascript.get_expression(target)
            && input
                .component
                .javascript
                .parentheses(oxc_span::GetSpan::span(pair))
                > 0
        {
            return invalid(
                "bind_invalid_parens",
                format!(
                    "`bind:{}={{get, set}}` must not have surrounding parentheses",
                    a.name.text(source)
                ),
                a.span,
            );
        }
        if let AttributeValue::Bind(target) = a.value
            && !binds_a_name(input.component.javascript, target)
        {
            return invalid(
                "bind_invalid_expression",
                "Can only bind to an Identifier or MemberExpression or a `{get, set}` pair",
                a.span,
            );
        }
    }
    Ok(())
}

/// Upstream's `bind_invalid_expression` test: a `{get, set}` pair, or a member chain that starts
/// from a name, with no optional chain in it, which cannot be assigned to.
fn binds_a_name(javascript: &Tree, target: ExpressionIdentifier) -> bool {
    // Upstream erases types before it analyzes the template.
    let mut link = javascript.get_expression(target).get_inner_expression();
    if let Expression::SequenceExpression(sequence) = link {
        return sequence.expressions.len() == 2;
    }
    while let Some(member) = link.as_member_expression() {
        link = member.object().get_inner_expression();
    }
    matches!(link, Expression::Identifier(_))
}
