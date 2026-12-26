//! The `svelte-ignore` comment that silences a compiler warning, as the official Svelte language
//! server's quick fix writes it.
//!
//! In the markup the comment goes on a line of its own before the innermost element or block that
//! holds the warning; in a script, before the innermost node that holds it.

use oxc_ast::AstKind;
use oxc_ast_visit::Visit;
use oxc_span::GetSpan;
use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{Component, Range, TemplateNode};

/// Where to insert the comment that ignores the warning `code` at `warned`, and the comment with
/// its indentation and line break; `None` in a style sheet, which the server leaves alone.
#[must_use]
pub fn svelte_ignore(
    component: &Component,
    text: &str,
    warned: Span,
    code: &str,
) -> Option<(u32, String)> {
    let holds = |span: Span| {
        span.start_offset <= warned.start_offset && warned.end_offset <= span.end_offset
    };
    let (start, comment) = if let Some(script) =
        component.scripts().find(|script| holds(script.span))
    {
        let mut innermost = Innermost {
            warned,
            start: script.span.start_offset,
        };
        innermost.visit_program(component.javascript.get_program(script.program));
        (innermost.start, format!("// svelte-ignore {code}"))
    } else {
        let root = component.root.present()?.get(&component.children);
        let first = component.node(*root.first()?).span();
        let last = component.node(*root.last()?).span();
        if !holds(Span::new(first.start_offset, last.end_offset))
            || component
                .style
                .as_ref()
                .is_some_and(|style| holds(style.span))
        {
            return None;
        }
        let start = in_fragment(component, component.root, &holds).unwrap_or(first.start_offset);
        (start, format!("<!-- svelte-ignore {code} -->"))
    };
    let line = text[..start as usize]
        .rfind(['\n', '\r'])
        .map_or(0, |end| end + 1);
    let indentation: String = (text[line..].chars())
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let line_break = if text.contains("\r\n") { "\r\n" } else { "\n" };
    Some((line as u32, format!("{indentation}{comment}{line_break}")))
}

/// Where the innermost element or block of `nodes` that `holds` takes starts.
fn in_fragment(component: &Component, nodes: Range, holds: &dyn Fn(Span) -> bool) -> Option<u32> {
    let nodes = nodes.present()?.get(&component.children);
    let node = nodes.iter().map(|&id| component.node(id)).find(|node| {
        !matches!(
            node,
            TemplateNode::Text { .. } | TemplateNode::Comment { .. }
        ) && holds(node.span())
    })?;
    if !matches!(
        node,
        TemplateNode::Element { .. }
            | TemplateNode::If { .. }
            | TemplateNode::Each { .. }
            | TemplateNode::Key { .. }
            | TemplateNode::Await { .. }
            | TemplateNode::Snippet { .. }
    ) {
        return None;
    }
    let inner = crate::fragments(node).find_map(|fragment| in_fragment(component, fragment, holds));
    Some(inner.unwrap_or_else(|| node.span().start_offset))
}

/// Finds where the innermost node that holds `warned` starts.
struct Innermost {
    warned: Span,
    start: u32,
}

impl<'a> Visit<'a> for Innermost {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        let span = kind.span();
        if span.start <= self.warned.start_offset && self.warned.end_offset <= span.end {
            self.start = span.start;
        }
    }
}

#[cfg(test)]
mod tests;
