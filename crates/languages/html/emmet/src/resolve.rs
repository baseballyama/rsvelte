//! Puts what a snippet stands for where its name is written, such as `img[src alt]/` for `img`.

use crate::settings::Settings;
use crate::unroll::{Node, deepest, unrolled};

/// Resolves each node of `nodes` whose name is a snippet's.
pub(crate) fn resolve(nodes: &mut Vec<Node>, settings: &Settings) {
    within(nodes, settings, &mut Vec::new());
}

/// Resolves `nodes`, which stand in the snippets `outer`.
fn within<'a>(nodes: &mut Vec<Node>, settings: &'a Settings, outer: &mut Vec<&'a str>) {
    for mut node in std::mem::take(nodes) {
        let Some(mut snippet) = snippet(&node, settings, outer) else {
            within(&mut node.children, settings, outer);
            nodes.push(node);
            continue;
        };
        for top in &mut snippet {
            merge(&node, top, settings.output.reverse_attributes);
        }
        if let Some(last) = snippet.last_mut() {
            within(&mut node.children, settings, outer);
            deepest(last).children = node.children;
        }
        nodes.append(&mut snippet);
    }
}

/// The nodes of the snippet `node` names, resolved; `None` in the snippet itself, such as `img` in
/// the snippet of that name.
fn snippet<'a>(node: &Node, settings: &'a Settings, outer: &mut Vec<&'a str>) -> Option<Vec<Node>> {
    let snippet = settings.snippets.get(node.name.as_deref()?)?;
    if snippet.is_empty() || outer.contains(&snippet) {
        return None;
    }
    let mut nodes = unrolled(snippet, settings)?;
    outer.push(snippet);
    within(&mut nodes, settings, outer);
    outer.pop();
    Some(nodes)
}

/// Gives `top`, a node of the snippet `node` names, what is written on `node`.
fn merge(node: &Node, top: &mut Node, reverse_attributes: bool) {
    if let Some(written) = &node.attributes {
        let attributes = top.attributes.get_or_insert_default();
        let at = if reverse_attributes {
            0
        } else {
            attributes.len()
        };
        attributes.splice(at..at, written.iter().cloned());
    }
    top.self_closing |= node.self_closing;
    if let Some(value) = &node.value {
        top.value = Some(value.clone());
    }
    top.repetition = node.repetition.or(top.repetition);
}
