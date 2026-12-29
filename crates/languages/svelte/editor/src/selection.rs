//! The ranges an editor grows a selection through in a component's markup, as the official Svelte
//! language server's Svelte part gives them.
//!
//! The server walks the compiler's legacy tree, the shape Svelte 4 wrote, from the root's
//! children inward: at each level the first node, in the order of its fields, whose span holds the
//! cursor is the next range in. Expressions are `ESTree` nodes, walked the same way.

mod javascript;
mod places;

use oxc_ast::ast::{BindingPattern, FormalParameter};
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::task::{Task, TaskOutput};
use rsvelte_kernel::source::document::Document;
use rsvelte_kernel::source::positions::{LineBreaks, LineIndex, Span};
use rsvelte_svelte_syntax::syntax_tree::{
    Attribute, AttributeKind, AttributeValue, Component, Part, Range, TemplateNode,
    TemplateNodeIdentifier,
};
use rsvelte_typescript_tree::{ExpressionIdentifier, PatternIdentifier, node_span};

/// The identifier of the task that writes the ranges at the places the oracle asks at.
pub const TASK: &str = "svelte.selection/default";

/// The ranges around byte `offset` of `text`, from the innermost out; `None` in a script or the
/// style sheet, or where no node of the markup holds it.
#[must_use]
pub fn ranges(component: &Component, text: &str, offset: u32) -> Option<Vec<Span>> {
    let contents = [
        component.instance.as_ref().map(|script| script.content),
        component.module.as_ref().map(|script| script.content),
        component.style.as_ref().map(|style| style.content),
    ];
    if contents
        .into_iter()
        .flatten()
        .any(|content| holds(content, offset))
    {
        return None;
    }
    let mut walk = Walk {
        component,
        text,
        offset,
        found: Vec::new(),
    };
    walk.nodes(component.children(component.root));
    walk.found.reverse();
    (!walk.found.is_empty()).then_some(walk.found)
}

const fn holds(span: Span, offset: u32) -> bool {
    span.start_offset <= offset && offset <= span.end_offset
}

struct Walk<'w> {
    component: &'w Component,
    text: &'w str,
    offset: u32,
    /// From the outermost in.
    found: Vec<Span>,
}

impl<'w> Walk<'w> {
    /// Takes `span` as the next range in if it holds the cursor.
    fn enter(&mut self, span: Span) -> bool {
        let span = self.placed(span);
        let held = holds(span, self.offset);
        if held {
            self.found.push(span);
        }
        held
    }

    /// Where the server places `span`: the compiler counts without a byte order mark, and the
    /// server reads its offsets in the text with it, a character early.
    fn placed(&self, span: Span) -> Span {
        if !self.text.starts_with('\u{feff}') {
            return span;
        }
        let back = |at: u32| {
            let before = self
                .text
                .get(..at as usize)
                .and_then(|text| text.chars().next_back());
            at - before.map_or(0, |c| c.len_utf8() as u32)
        };
        Span::new(back(span.start_offset), back(span.end_offset))
    }

    fn nodes(&mut self, nodes: &[TemplateNodeIdentifier]) -> bool {
        nodes.iter().any(|&node| self.node(node))
    }

    /// The nodes of `range` the legacy tree keeps in a block.
    fn block_nodes(&mut self, range: Range) -> bool {
        let nodes = self.trimmed(range);
        nodes.iter().any(|&node| self.node(node))
    }

    /// The nodes of `range` without a first or last text that is only whitespace, as the legacy
    /// tree leaves them out of a block.
    fn trimmed(&self, range: Range) -> &'w [TemplateNodeIdentifier] {
        let mut nodes = self.component.children(range);
        let blank = |node: Option<&TemplateNodeIdentifier>| {
            node.is_some_and(|&node| match self.component.node(node) {
                TemplateNode::Text { span } => (span.text(self.text).bytes())
                    .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')),
                _ => false,
            })
        };
        if blank(nodes.first()) {
            nodes = &nodes[1..];
        }
        if blank(nodes.last()) {
            nodes = &nodes[..nodes.len() - 1];
        }
        nodes
    }

    fn start(&self, range: Range) -> Option<u32> {
        let first = self.component.children(range).first()?;
        Some(self.component.node(*first).span().start_offset)
    }

    fn end(&self, range: Range) -> Option<u32> {
        let last = self.component.children(range).last()?;
        Some(self.component.node(*last).span().end_offset)
    }

    /// Where the last `{` at or before `at` is, as `source.lastIndexOf('{', at)` finds it.
    fn brace_before(&self, at: u32, brace: char) -> Option<u32> {
        let end = (at as usize + 1).min(self.text.len());
        self.text.get(..end)?.rfind(brace).map(|at| at as u32)
    }

    /// Takes `span` if it holds the cursor, then the first of its children that does.
    fn inside(&mut self, span: Span, children: impl FnOnce(&mut Self) -> bool) -> bool {
        if !self.enter(span) {
            return false;
        }
        children(self);
        true
    }

    fn node(&mut self, id: TemplateNodeIdentifier) -> bool {
        let component = self.component;
        match *component.node(id) {
            TemplateNode::Text { span } | TemplateNode::Comment { span, .. } => self.enter(span),
            TemplateNode::Expression { expression, span }
            | TemplateNode::Html { expression, span }
            | TemplateNode::Render { expression, span } => {
                self.inside(span, |walk| walk.expression(expression))
            }
            TemplateNode::Const { declaration, span } => self.const_tag(declaration, span),
            TemplateNode::Declaration { declaration, span } => {
                let declaration = component.javascript.get_declaration(declaration);
                self.inside(span, |walk| javascript::walk(declaration, walk))
            }
            TemplateNode::Debug {
                identifiers, span, ..
            } => self.inside(span, |walk| {
                (component.debug_identifiers(identifiers).iter())
                    .any(|&identifier| walk.expression(identifier))
            }),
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
                elseif,
                span,
            } => self.if_block(test, consequent, alternate, elseif, span),
            TemplateNode::Each {
                expression,
                context,
                key,
                body,
                fallback,
                has_fallback,
                span,
                ..
            } => self.inside(span, |walk| {
                let found = walk.block_nodes(body)
                    || context.is_some_and(|context| walk.pattern(context))
                    || walk.expression(expression)
                    || key.is_some_and(|key| walk.expression(key));
                found || has_fallback && walk.else_block(fallback, walk.start(fallback), span)
            }),
            TemplateNode::Key {
                expression,
                body,
                span,
            } => self.inside(span, |walk| {
                walk.expression(expression) || walk.block_nodes(body)
            }),
            TemplateNode::Await {
                expression,
                value,
                error,
                pending,
                then,
                catch,
                span,
            } => self.inside(span, |walk| {
                walk.expression(expression)
                    || value.is_some_and(|value| walk.pattern(value))
                    || error.is_some_and(|error| walk.pattern(error))
                    || walk.await_branches(expression, [pending, then, catch])
            }),
            TemplateNode::Snippet {
                name,
                parameters,
                body,
                span,
                ..
            } => self.inside(span, |walk| {
                let name = node_span(component.javascript.get_expression(name));
                let parameters = component.javascript.get_parameters(parameters);
                walk.enter(name)
                    || (parameters.items.iter()).any(|parameter| walk.parameter(parameter))
                    || (parameters.rest.as_ref())
                        .is_some_and(|rest| javascript::walk(&**rest, walk))
                    || walk.block_nodes(body)
            }),
        }
    }

    /// `{@const id = init}`, which the legacy tree reads as an assignment from after `const `.
    fn const_tag(
        &mut self,
        declaration: rsvelte_typescript_tree::DeclarationIdentifier,
        span: Span,
    ) -> bool {
        let declaration = self.component.javascript.get_declaration(declaration);
        self.inside(span, |walk| {
            let Some(declarator) = declaration.declarations.first() else {
                return false;
            };
            let assignment = Span::new(span.start_offset + 8, span.end_offset - 1);
            walk.inside(assignment, |walk| {
                let left = match &declarator.id {
                    BindingPattern::BindingIdentifier(id) => {
                        walk.enter(Span::new(id.span.start, id.span.end))
                    }
                    pattern => javascript::walk(pattern, walk),
                };
                left || (declarator.init.as_ref()).is_some_and(|init| javascript::walk(init, walk))
            })
        })
    }

    /// The pending, then and catch branches of an `{#await}` whose expression is `tested`, each
    /// placed as the legacy tree places it.
    fn await_branches(&mut self, tested: ExpressionIdentifier, branches: [Range; 3]) -> bool {
        let tested = self.component.javascript.get_expression(tested);
        let tested_end = node_span(tested).end_offset;
        let after_tag = (self.text.get(tested_end as usize..))
            .and_then(|rest| rest.find('}'))
            .map(|at| tested_end + at as u32 + 1);
        let mut previous_end: Option<u32> = None;
        for (index, branch) in branches.into_iter().enumerate() {
            let Some(branch) = branch.present() else {
                // A missing branch spans `null` to `null`, which JavaScript compares as 0.
                if self.offset == 0 {
                    return self.enter(Span::new(0, 0));
                }
                continue;
            };
            let start = previous_end.or_else(|| self.start(branch)).or(after_tag);
            let end = self.end(branch).or_else(|| match previous_end {
                None if index == 0 => start,
                reached => (self.brace_before(reached.unwrap_or(tested_end), '}')).map(|at| at + 1),
            });
            // An empty branch can end before it starts, and then holds no place.
            let (Some(start), Some(end)) = (start, end) else {
                previous_end = end;
                continue;
            };
            if start > end {
                previous_end = Some(end);
                continue;
            }
            let nodes = self.component.children(branch);
            if self.inside(Span::new(start, end), |walk| walk.nodes(nodes)) {
                return true;
            }
            previous_end = Some(end);
        }
        false
    }

    fn if_block(
        &mut self,
        test: ExpressionIdentifier,
        consequent: Range,
        alternate: Option<Range>,
        elseif: bool,
        span: Span,
    ) -> bool {
        let start = if elseif {
            self.start(consequent)
                .or_else(|| self.brace_before(span.end_offset - 1, '{'))
                .unwrap_or(span.start_offset)
        } else {
            span.start_offset
        };
        if !self.enter(Span::new(start, span.end_offset)) {
            return false;
        }
        if self.expression(test) || self.block_nodes(consequent) {
            return true;
        }
        if let Some(alternate) = alternate {
            // An `{:else if}` starts the else block where its own branch's nodes start.
            let nodes = self.component.children(alternate);
            let start = match nodes {
                [only] => match *self.component.node(*only) {
                    TemplateNode::If {
                        consequent,
                        elseif: true,
                        ..
                    } => self.start(consequent),
                    _ => self.start(alternate),
                },
                _ => self.start(alternate),
            };
            self.else_block(alternate, start, span);
        }
        true
    }

    /// The `{:else}` of a block that ends at `block`, with its nodes `range` that start at
    /// `start`.
    fn else_block(&mut self, range: Range, start: Option<u32>, block: Span) -> bool {
        let Some(end) = self.brace_before(block.end_offset - 1, '{') else {
            return false;
        };
        let start = start.unwrap_or(end);
        self.inside(Span::new(start, end), |walk| walk.block_nodes(range))
    }

    fn element(&mut self, name: Span, attributes: Range, children: Range, span: Span) -> bool {
        if !self.enter(span) {
            return false;
        }
        let component = self.component;
        let name = name.text(self.text);
        let attributes = component.attributes(attributes);
        // `svelte:element` and `svelte:component` hold their `this` before their attributes.
        let this = matches!(name, "svelte:element" | "svelte:component")
            .then(|| {
                (attributes.iter()).position(|attribute| {
                    attribute.kind == AttributeKind::Attribute
                        && attribute.name.text(self.text) == "this"
                })
            })
            .flatten();
        if let Some(this) = this
            && let AttributeValue::Parts(parts) = attributes[this].value
            && let Some(&Part::Expression { expression, .. }) = component.parts(parts).first()
            && self.expression(expression)
        {
            return true;
        }
        let found = (attributes.iter().enumerate())
            .filter(|&(index, _)| Some(index) != this)
            .any(|(_, attribute)| self.attribute(attribute));
        if found || name == "svelte:options" {
            return true;
        }
        // The legacy tree trims a boundary's children as it does a block's.
        let nodes = match name {
            "svelte:boundary" => self.trimmed(children),
            // Analysis moves a textarea's dynamic children into a `value` with no position.
            "textarea" => match component.children(children) {
                nodes @ [only] if matches!(component.node(*only), TemplateNode::Text { .. }) => {
                    nodes
                }
                _ => &[],
            },
            _ => component.children(children),
        };
        let text = span.text(self.text);
        let raw_text = matches!(name, "script" | "style") && !text.ends_with("/>");
        match text.rfind("</") {
            // A nested script or style holds one text, empty or not.
            Some(close) if raw_text && nodes.is_empty() => {
                let at = span.start_offset + close as u32;
                self.enter(Span::new(at, at));
            }
            _ => {
                self.nodes(nodes);
            }
        }
        true
    }

    fn attribute(&mut self, attribute: &Attribute) -> bool {
        let component = self.component;
        let value = match attribute.value {
            AttributeValue::Parts(parts) => component.parts(parts),
            AttributeValue::True => &[],
        };
        self.inside(attribute.span, |walk| match attribute.kind {
            // `{name}`: an `AttributeShorthand` around the name.
            AttributeKind::Attribute if attribute.shorthand => {
                walk.inside(attribute.name, |walk| walk.enter(attribute.name))
            }
            AttributeKind::Style if attribute.shorthand => false,
            AttributeKind::Attribute | AttributeKind::Style => {
                // `a=""`: one empty text, at the closing quote.
                let at = attribute.span.end_offset - 1;
                let empty = value.is_empty() && attribute.quoted && walk.enter(Span::new(at, at));
                empty || value.iter().any(|&part| walk.part(part))
            }
            // `bind:value` names its expression, from the name to the attribute's end.
            AttributeKind::Bind | AttributeKind::Class if attribute.shorthand => {
                let name =
                    (attribute.directive_name(&component.modifiers)).unwrap_or(attribute.name);
                walk.enter(Span::new(name.start_offset, attribute.span.end_offset))
            }
            _ => walk.parts_expression(value),
        })
    }

    fn parts_expression(&mut self, value: &[Part]) -> bool {
        match value.first() {
            Some(&Part::Expression { expression, .. }) => self.expression(expression),
            _ => false,
        }
    }

    fn part(&mut self, part: Part) -> bool {
        match part {
            Part::Text(span) => self.enter(span),
            Part::Expression { expression, span } => {
                self.inside(span, |walk| walk.expression(expression))
            }
        }
    }

    fn expression(&mut self, expression: ExpressionIdentifier) -> bool {
        let expression = self.component.javascript.get_expression(expression);
        javascript::walk(expression, self)
    }

    /// A block's pattern, which the parser reads itself when it is a name.
    fn pattern(&mut self, pattern: PatternIdentifier) -> bool {
        let parameter = self.component.javascript.get_pattern(pattern);
        match &parameter.pattern {
            BindingPattern::BindingIdentifier(id) if parameter.initializer.is_none() => {
                self.enter(Span::new(id.span.start, id.span.end))
            }
            _ => self.parameter(parameter),
        }
    }

    fn parameter(&mut self, parameter: &FormalParameter<'_>) -> bool {
        javascript::walk(parameter, self)
    }
}

pub(crate) struct Selections;

impl Task for Selections {
    fn identifier(&self) -> &'static str {
        TASK
    }

    fn applies(&self, document: &Document) -> bool {
        rsvelte_svelte_syntax::matches(document)
    }

    fn run(&self, context: &DocumentContext<'_>, out: &mut TaskOutput) {
        // The oracle picks the places from the compiler's tree, so it has none where that fails.
        let component = match rsvelte_svelte_syntax::fully_parsed(context) {
            Ok(component) => component,
            Err(error) => return out.diagnostics.push(error.clone()),
        };
        let text = context.source_text();
        out.file("selection.txt", listed(component, text));
    }
}

/// The ranges at each place the oracle asks at, a line each: where it was asked, then each range
/// from the innermost out. A place without ranges has no line.
fn listed(component: &Component, text: &str) -> String {
    let lines = LineIndex::with_breaks(text, LineBreaks::LanguageServer);
    let at = |byte: u32| {
        let at = lines.line_column(byte);
        format!("{}:{}", at.line - 1, at.column)
    };
    let mut out = String::new();
    for offset in places::edges(component, text) {
        let Some(found) = ranges(component, text, offset) else {
            continue;
        };
        out.push_str(&at(offset));
        for span in found {
            out.push(' ');
            out.push_str(&at(span.start_offset));
            out.push('-');
            out.push_str(&at(span.end_offset));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
