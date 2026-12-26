//! The snippets of the official Svelte extension, which the server serves to every editor.
//!
//! Its blocks surround a selection in a component's markup, and its exports for `SvelteKit`
//! complete in a JavaScript or TypeScript file.

use rsvelte_kernel::source::positions::Span;
use rsvelte_svelte_syntax::syntax_tree::{Component, Range, TemplateNode, TemplateNodeIdentifier};

use crate::completion::{Completion, Kind};
use crate::hover::Contents;

/// A snippet: the word that completes it, what it says it is, and its text, with its lines
/// joined.
pub(crate) struct Snippet {
    pub(crate) prefix: &'static str,
    pub(crate) description: &'static str,
    pub(crate) body: &'static str,
}

/// Where a block's text puts the selection it surrounds.
const SELECTION: &str = "$TM_SELECTED_TEXT";

/// The blocks, which the extension names by `prefix` and offers only to surround a selection.
pub(crate) const BLOCKS: &[Snippet] = &[
    Snippet {
        prefix: "if",
        description: "if block",
        body: "{#if ${1:condition}}\n\t$TM_SELECTED_TEXT$0\n{/if}",
    },
    Snippet {
        prefix: "await",
        description: "await block",
        body: "{#await ${1:promise}}\n\t$TM_SELECTED_TEXT$0\n{/await}",
    },
    Snippet {
        prefix: "await then shorthand",
        description: "await block without pending state",
        body: "{#await ${1:promise} then $2}\n\t$TM_SELECTED_TEXT$0\n{/await}",
    },
    Snippet {
        prefix: "each",
        description: "each block",
        body: "{#each ${1:array} as ${2:item}}\n\t$TM_SELECTED_TEXT$0\n{/each}",
    },
    Snippet {
        prefix: "key",
        description: "key block",
        body: "{#key ${1:key}}\n\t$TM_SELECTED_TEXT$0\n{/key}",
    },
    Snippet {
        prefix: "snippet",
        description: "snippet block",
        body: "{#snippet ${1:snippet}(${2:parameter})}\n\t$TM_SELECTED_TEXT$0\n{/snippet}",
    },
];

/// `SvelteKit`'s exports in a JavaScript file.
pub(crate) const JAVASCRIPT: &[Snippet] = &[
    Snippet {
        prefix: "kitEndpoint",
        description: "SvelteKit Endpoint",
        body: "/** @type {import('./\\$types').RequestHandler} */\n\
               export async function ${1|GET,POST,PUT,PATCH,DELETE|}($2) {\n\
               \t$3\n\
               \treturn new Response();\n\
               }",
    },
    Snippet {
        prefix: "kitActions",
        description: "SvelteKit Actions",
        body: "/** @type {import('./\\$types').Actions} */\nexport const actions = {\n\t$1\n};",
    },
    Snippet {
        prefix: "kitLoad",
        description: "SvelteKit Load",
        body: concat!(
            "/** @type {import('./\\$types').",
            "${1|PageLoad,PageServerLoad,LayoutLoad,LayoutServerLoad|}} */\n",
            "export async function load($2) {\n",
            "\t$3\n",
            "}",
        ),
    },
    // The extension's type reads `{import('./\$types').ParamMatcher */`, which neither closes
    // nor names a module that has the type.
    Snippet {
        prefix: "kitParamMatcher",
        description: "SvelteKit Param Matcher",
        body: "/** @type {import('@sveltejs/kit').ParamMatcher} */\n\
               export function match(param) {\n\
               \treturn $1;\n\
               }",
    },
];

/// `SvelteKit`'s exports in a TypeScript file.
pub(crate) const TYPESCRIPT: &[Snippet] = &[
    Snippet {
        prefix: "kitEndpoint",
        description: "SvelteKit Endpoint",
        body: "export const ${1|GET,POST,PUT,PATCH,DELETE|}: RequestHandler = async ($2) => {\n\
               \t$3\n\
               \treturn new Response();\n\
               };",
    },
    Snippet {
        prefix: "kitActions",
        description: "SvelteKit Actions",
        body: "export const actions: Actions = {\n\t$1\n};",
    },
    Snippet {
        prefix: "kitLoad",
        description: "SvelteKit Load",
        body: concat!(
            "export const load: ${1|PageLoad,PageServerLoad,LayoutLoad,LayoutServerLoad|} = ",
            "async ($2) => {\n",
            "\t$3\n",
            "};",
        ),
    },
    Snippet {
        prefix: "kitParamMatcher",
        description: "SvelteKit Param Matcher",
        body: "import type { ParamMatcher } from '@sveltejs/kit';\n\
               \n\
               export const match: ParamMatcher = (param) => {\n\
               \treturn $1;\n\
               };",
    },
];

/// The `SvelteKit` exports to complete at byte `offset` of the script `text`, a TypeScript one
/// when `typescript`: where the word being typed starts its line, as a statement does.
#[must_use]
pub fn in_script(text: &str, offset: u32, typescript: bool) -> Vec<Completion> {
    let before = &text[..offset as usize];
    let word = before.len()
        - (before.bytes().rev())
            .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
            .count();
    let line = &before[before[..word].rfind(['\n', '\r']).map_or(0, |end| end + 1)..word];
    if !line.bytes().all(|byte| byte == b' ' || byte == b'\t') {
        return Vec::new();
    }
    let span = Span::new(word as u32, offset);
    let snippets = if typescript { TYPESCRIPT } else { JAVASCRIPT };
    (snippets.iter())
        .map(|snippet| Completion {
            label: snippet.prefix.to_owned(),
            kind: Kind::Snippet,
            sort_text: None,
            filter_text: None,
            snippet: true,
            span,
            new_text: snippet.body.to_owned(),
            documentation: Some(Contents::Text(snippet.description.to_owned())),
            suggest_again: false,
        })
        .collect()
}

/// A block that surrounds a selection.
#[derive(Debug, PartialEq, Eq)]
pub struct Surround {
    pub description: &'static str,
    /// The text it replaces: the selection, without the whitespace at its ends.
    pub span: Span,
    /// The text that replaces it, with tab stops such as `$1`.
    pub snippet: String,
    /// The same without tab stops, each written as its placeholder or as nothing.
    pub plain: String,
}

/// The blocks that can surround `selection` of `text`, the component `component` reads.
///
/// There are none unless the selection, without the whitespace at its ends, starts and ends among
/// the nodes of one fragment, or in their text.
#[must_use]
pub fn surround(component: &Component, text: &str, selection: Span) -> Vec<Surround> {
    let selected = selection.text(text);
    let start = selection.start_offset + (selected.len() - selected.trim_start().len()) as u32;
    let end = selection.start_offset + selected.trim_end().len() as u32;
    if start >= end || !in_one_fragment(component, component.root, start, end) {
        return Vec::new();
    }
    let span = Span::new(start, end);
    let line_start = text[..start as usize]
        .rfind(['\n', '\r'])
        .map_or(0, |end| end + 1);
    let indentation: String = (text[line_start..].chars())
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    // VS Code moves each later line of a snippet in to where its first starts; a plain edit stays
    // as it is written.
    let relative = reindented(span.text(text), &indentation, "\t");
    let absolute = reindented(span.text(text), &indentation, &format!("{indentation}\t"));
    (BLOCKS.iter())
        .map(|block| Surround {
            description: block.description,
            span,
            snippet: block.body.replace(SELECTION, &escaped(&relative)),
            plain: without_tab_stops(&block.body.replace('\n', &format!("\n{indentation}")))
                .replace(SELECTION, &absolute),
        })
        .collect()
}

/// Whether `start` and `end` lie in the fragment `nodes`, or in one fragment inside it: each at
/// the edge of a node or in a text.
fn in_one_fragment(component: &Component, nodes: Range, start: u32, end: u32) -> bool {
    let Some(nodes) = nodes.present().map(|nodes| nodes.get(&component.children)) else {
        return false;
    };
    let holding = |offset: u32, after: bool| {
        nodes.iter().copied().find(|&id| {
            let span = component.node(id).span();
            if after {
                span.start_offset < offset && offset <= span.end_offset
            } else {
                span.start_offset <= offset && offset < span.end_offset
            }
        })
    };
    let (Some(first), Some(last)) = (holding(start, false), holding(end, true)) else {
        return false;
    };
    let is_text =
        |id: TemplateNodeIdentifier| matches!(component.node(id), TemplateNode::Text { .. });
    let (first_span, last_span) = (component.node(first).span(), component.node(last).span());
    if first == last
        && !is_text(first)
        && (start, end) != (first_span.start_offset, first_span.end_offset)
    {
        return fragments(component.node(first))
            .any(|fragment| in_one_fragment(component, fragment, start, end));
    }
    (is_text(first) || start == first_span.start_offset)
        && (is_text(last) || end == last_span.end_offset)
}

/// The fragments directly inside `node`.
fn fragments(node: &TemplateNode) -> impl Iterator<Item = Range> {
    let fragments = match *node {
        TemplateNode::Element { children, .. } => [Some(children), None, None],
        TemplateNode::If {
            consequent,
            alternate,
            ..
        } => [Some(consequent), alternate, None],
        TemplateNode::Each {
            body,
            fallback,
            has_fallback,
            ..
        } => [Some(body), has_fallback.then_some(fallback), None],
        TemplateNode::Key { body, .. } | TemplateNode::Snippet { body, .. } => {
            [Some(body), None, None]
        }
        TemplateNode::Await {
            pending,
            then,
            catch,
            ..
        } => [Some(pending), Some(then), Some(catch)],
        _ => [None, None, None],
    };
    fragments.into_iter().flatten()
}

/// `selected`, whose first line starts after `indentation`, with each later line that is not blank
/// moved from `indentation` to `prefix`.
fn reindented(selected: &str, indentation: &str, prefix: &str) -> String {
    let mut lines = selected.split('\n');
    let mut out = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        out.push('\n');
        if !line.trim().is_empty() {
            out.push_str(prefix);
            out.push_str(line.strip_prefix(indentation).unwrap_or(line));
        }
    }
    out
}

/// `text` as a snippet writes it, so that none of it reads as a tab stop.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '$' | '}' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `snippet` with each tab stop written as its placeholder, or as nothing.
fn without_tab_stops(snippet: &str) -> String {
    let mut out = String::with_capacity(snippet.len());
    let mut rest = snippet;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(inner) = rest.strip_prefix('{') {
            let close = inner.find('}').unwrap_or(inner.len());
            let stop = &inner[..close];
            let digits = stop.bytes().take_while(u8::is_ascii_digit).count();
            if let Some(placeholder) = stop[digits..].strip_prefix(':') {
                out.push_str(placeholder);
            } else if let Some(choices) = stop[digits..].strip_prefix('|') {
                out.push_str(choices.split([',', '|']).next().unwrap_or_default());
            }
            rest = inner.get(close + 1..).unwrap_or_default();
        } else {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                out.push('$');
            }
            rest = &rest[digits..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;
