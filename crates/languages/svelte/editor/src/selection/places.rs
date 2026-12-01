//! The places the oracle asks for selection ranges at: where each node of the markup starts and
//! ends, its attributes and their values too, and where each of their expressions starts.

use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{
    Attribute, AttributeKind, AttributeValue, Component, Part, Range, TemplateNode,
    TemplateNodeIdentifier,
};
use rsvelte_typescript_tree::{ExpressionIdentifier, node_span};

/// Where each node of the markup starts and ends, its attributes and their values too, and where
/// each of their expressions starts, as the oracle asks.
pub(super) fn edges(component: &Component, text: &str) -> Vec<u32> {
    let mut edges = Edges {
        component,
        text,
        offsets: Vec::new(),
    };
    let root = component.children(component.root);
    for &node in root {
        let is_options = matches!(component.node(node),
            TemplateNode::Element { name, .. } if name.text(text) == "svelte:options");
        if !is_options {
            edges.node(node);
        }
    }
    let mut offsets = edges.offsets;
    offsets.sort_unstable();
    offsets.dedup();
    offsets
}

struct Edges<'e> {
    component: &'e Component,
    text: &'e str,
    offsets: Vec<u32>,
}

impl Edges<'_> {
    fn span(&mut self, span: Span) {
        self.offsets.extend([span.start_offset, span.end_offset]);
    }

    fn expression(&mut self, expression: ExpressionIdentifier) {
        let expression = self.component.javascript.get_expression(expression);
        self.offsets
            .push(node_span(expression.without_parentheses()).start_offset);
    }

    fn nodes(&mut self, range: Range) {
        for &node in self.component.children(range) {
            self.node(node);
        }
    }

    fn node(&mut self, id: TemplateNodeIdentifier) {
        let component = self.component;
        let node = component.node(id);
        match *node {
            TemplateNode::If {
                elseif: true, span, ..
            } => {
                let brace = self.text[..span.start_offset as usize].rfind('{');
                let start = brace.map_or(span.start_offset, |at| at as u32);
                self.span(Span::new(start, span.end_offset));
            }
            _ => self.span(node.span()),
        }
        match *node {
            TemplateNode::Expression { expression, .. }
            | TemplateNode::Html { expression, .. }
            | TemplateNode::Render { expression, .. }
            | TemplateNode::Key { expression, .. } => self.expression(expression),
            TemplateNode::Snippet { name, .. } => self.expression(name),
            _ => {}
        }
        match *node {
            TemplateNode::Element {
                name,
                attributes,
                children,
                span,
                ..
            } => self.element(name, attributes, children, span),
            TemplateNode::If {
                test,
                consequent,
                alternate,
                ..
            } => {
                self.expression(test);
                self.nodes(consequent);
                if let Some(alternate) = alternate {
                    self.nodes(alternate);
                }
            }
            TemplateNode::Each {
                expression,
                key,
                body,
                fallback,
                has_fallback,
                ..
            } => {
                self.expression(expression);
                self.nodes(body);
                if let Some(key) = key {
                    self.expression(key);
                }
                if has_fallback {
                    self.nodes(fallback);
                }
            }
            TemplateNode::Await {
                expression,
                value,
                pending,
                then,
                catch,
                ..
            } => {
                self.expression(expression);
                // The oracle walks `value` as an attribute's, so the then value's pattern too.
                if let Some(value) = value {
                    // Without its type, which the compiler drops.
                    let pattern = component.javascript.get_pattern(value).pattern.span();
                    self.span(Span::new(pattern.start, pattern.end));
                }
                for branch in [pending, then, catch] {
                    if let Some(branch) = branch.present() {
                        self.nodes(branch);
                    }
                }
            }
            TemplateNode::Key { body, .. } | TemplateNode::Snippet { body, .. } => self.nodes(body),
            _ => {}
        }
    }

    fn element(&mut self, name: Span, attributes: Range, children: Range, span: Span) {
        let component = self.component;
        let name = name.text(self.text);
        // The compiler takes the first `this` out; another stays an attribute.
        let mut this = matches!(name, "svelte:element" | "svelte:component");
        for attribute in component.attributes(attributes) {
            let is_this = this
                && attribute.kind == AttributeKind::Attribute
                && attribute.name.text(self.text) == "this";
            if is_this {
                this = false;
                if let AttributeValue::Parts(parts) = attribute.value {
                    match component.parts(parts).first() {
                        Some(&Part::Expression { expression, .. }) => {
                            self.expression(expression);
                        }
                        Some(&Part::Text(span)) => self.offsets.push(span.start_offset),
                        None => {}
                    }
                }
            } else {
                self.attribute(attribute);
            }
        }
        let nodes = component.children(children);
        let text = span.text(self.text);
        let raw_text = matches!(name, "script" | "style") && !text.ends_with("/>");
        match text.rfind("</") {
            Some(close) if raw_text && nodes.is_empty() => {
                self.offsets.push(span.start_offset + close as u32);
            }
            _ => self.nodes(children),
        }
    }

    fn attribute(&mut self, attribute: &Attribute) {
        self.span(attribute.span);
        let component = self.component;
        let parts = match attribute.value {
            AttributeValue::Parts(parts) => component.parts(parts),
            AttributeValue::True => &[],
        };
        match attribute.kind {
            AttributeKind::Attribute if attribute.shorthand => {
                self.span(attribute.name);
            }
            AttributeKind::Attribute | AttributeKind::Style => {
                if attribute.kind == AttributeKind::Style && attribute.shorthand {
                    return;
                }
                if parts.is_empty() && attribute.quoted {
                    let at = attribute.span.end_offset - 1;
                    self.offsets.push(at);
                }
                for &part in parts {
                    match part {
                        Part::Text(span) => self.span(span),
                        Part::Expression { expression, span } => {
                            self.span(span);
                            self.expression(expression);
                        }
                    }
                }
            }
            AttributeKind::Bind | AttributeKind::Class if attribute.shorthand => {
                let name = attribute
                    .directive_name(&component.modifiers)
                    .unwrap_or(attribute.name);
                self.offsets.push(name.start_offset);
            }
            _ => {
                if let Some(&Part::Expression { expression, .. }) = parts.first() {
                    self.expression(expression);
                }
            }
        }
    }
}
